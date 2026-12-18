package id.co.ramaputra.dms;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Network;
import android.os.Build;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.UUID;

/**
 * Notifications without a push service: a periodic job asks the website for the account's unread notifications with a
 * read-only device token the signed-in page hands over. The WebView's session is never used here (its refresh token
 * works once). Contract: the backend's docs/notifications/FE_GUIDE_PUSH.md.
 */
final class Push {
    static final String EXTRA_TYPE = "push_type";
    static final String EXTRA_ID = "push_id";
    private static final String CHANNEL = "inbox";
    private static final int JOB = 1;
    /** The shortest period Android allows for a repeating job. */
    private static final long PERIOD_MS = 15 * 60 * 1000L;
    private static final int PAGES_PER_RUN = 3;
    private static final int TIMEOUT_MS = 15_000;
    private static final int MAX_ANSWER = 256 * 1024;

    private Push() {}

    private static SharedPreferences store(Context context) {
        return context.getSharedPreferences("push", Context.MODE_PRIVATE);
    }

    static synchronized String installationId(Context context) {
        String id = store(context).getString("installation", null);
        if (id == null) {
            id = UUID.randomUUID().toString();
            store(context).edit().putString("installation", id).apply();
        }
        return id;
    }

    /** Whether the system lets this app show notifications. */
    static boolean allowed(Context context) {
        return context.getSystemService(NotificationManager.class).areNotificationsEnabled();
    }

    static boolean asked(Context context) {
        return store(context).getBoolean("asked", false);
    }

    static void markAsked(Context context) {
        store(context).edit().putBoolean("asked", true).apply();
    }

    static void createChannel(Context context) {
        context.getSystemService(NotificationManager.class).createNotificationChannel(new NotificationChannel(
                CHANNEL, "Notifications", NotificationManager.IMPORTANCE_DEFAULT));
    }

    /** The page registered this phone. The same account keeps its place; another starts from its own latest. */
    static synchronized void save(Context context, long account, String token, long latestId) {
        if (account <= 0 || latestId < 0 || token == null || !token.startsWith("dpt_") || token.length() > 100) return;
        SharedPreferences store = store(context);
        boolean same = store.getLong("account", 0) == account && store.contains("cursor");
        if (!same) context.getSystemService(NotificationManager.class).cancelAll();
        SharedPreferences.Editor edit = store.edit().putLong("account", account).putString("token", token);
        if (!same) edit.putLong("cursor", latestId);
        edit.apply();
        schedule(context);
    }

    /** Signed out, switched off, or refused by the server: nothing of the account stays. */
    static synchronized void clear(Context context) {
        boolean had = store(context).contains("token");
        store(context).edit().remove("token").remove("account").remove("cursor").apply();
        context.getSystemService(JobScheduler.class).cancel(JOB);
        if (had) context.getSystemService(NotificationManager.class).cancelAll();
    }

    private static void schedule(Context context) {
        JobScheduler scheduler = context.getSystemService(JobScheduler.class);
        // Scheduling again would replace the job and restart its period on every opening of the app.
        if (scheduler.getPendingJob(JOB) != null) return;
        scheduler.schedule(new JobInfo.Builder(JOB, new ComponentName(context, PushJob.class))
                .setPeriodic(PERIOD_MS)
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .setPersisted(true)
                .build());
    }

    /** One run of the job, off the main thread. Failures wait for the next period. */
    static void fetch(Context context, JobParameters parameters) {
        try {
            for (int page = 0; page < PAGES_PER_RUN && !Thread.currentThread().isInterrupted(); page++) {
                if (!fetchPage(context, parameters)) return;
            }
        } catch (IOException | JSONException | RuntimeException ignored) {
            // The notifications stay in the website's inbox.
        }
    }

    /** True when the server has more for this run. */
    private static boolean fetchPage(Context context, JobParameters parameters) throws IOException, JSONException {
        String token;
        long cursor;
        synchronized (Push.class) {
            token = store(context).getString("token", null);
            cursor = store(context).getLong("cursor", 0);
        }
        if (token == null) return false;
        URL url = new URL(BuildConfig.HOME + "/api/backend/device/notifications?limit=20&after_id=" + cursor);
        Network network = Build.VERSION.SDK_INT >= 28 && parameters != null ? parameters.getNetwork() : null;
        HttpURLConnection connection = (HttpURLConnection) (network != null ? network.openConnection(url) : url.openConnection());
        try {
            // The token goes to the website only.
            connection.setInstanceFollowRedirects(false);
            connection.setConnectTimeout(TIMEOUT_MS);
            connection.setReadTimeout(TIMEOUT_MS);
            connection.setUseCaches(false);
            connection.setRequestProperty("X-Device-Token", token);
            int status = connection.getResponseCode();
            if (status == HttpURLConnection.HTTP_UNAUTHORIZED) {
                synchronized (Push.class) {
                    if (token.equals(store(context).getString("token", null))) clear(context);
                }
                return false;
            }
            if (status != HttpURLConnection.HTTP_OK) return false;
            JSONObject data;
            try (InputStream input = connection.getInputStream()) {
                data = new JSONObject(read(input)).getJSONObject("data");
            }
            synchronized (Push.class) {
                // Signed out or another account while the answer was on its way: show nothing of it.
                if (!token.equals(store(context).getString("token", null))) return false;
                JSONArray items = data.getJSONArray("items");
                for (int i = 0; i < items.length(); i++) show(context, items.getJSONObject(i));
                long latest = data.getLong("latest_id");
                store(context).edit().putLong("cursor", latest).apply();
                return data.optBoolean("has_more") && latest > cursor;
            }
        } finally {
            connection.disconnect();
        }
    }

    private static String read(InputStream input) throws IOException {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        byte[] chunk = new byte[4096];
        int count;
        while ((count = input.read(chunk)) != -1) {
            if (bytes.size() + count > MAX_ANSWER) throw new IOException("Answer too large");
            bytes.write(chunk, 0, count);
        }
        return bytes.toString("UTF-8");
    }

    private static void show(Context context, JSONObject item) throws JSONException {
        int id = (int) item.getLong("id");
        Intent open = new Intent(context, MainActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP | Intent.FLAG_ACTIVITY_SINGLE_TOP)
                .putExtra(EXTRA_TYPE, item.optString("reference_type"))
                .putExtra(EXTRA_ID, item.optLong("reference_id"));
        // The request code keeps each notification's extras apart.
        PendingIntent tap = PendingIntent.getActivity(context, id, open,
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        String body = item.optString("body");
        int icon = context.getResources().getIdentifier("ic_notification", "drawable", context.getPackageName());
        context.getSystemService(NotificationManager.class).notify(id, new Notification.Builder(context, CHANNEL)
                .setSmallIcon(icon)
                .setContentTitle(item.optString("title"))
                .setContentText(body)
                .setStyle(new Notification.BigTextStyle().bigText(body))
                .setContentIntent(tap)
                .setAutoCancel(true)
                .build());
    }

    /** A notification the person asked for from the page, to see that notifications reach them. */
    static void test(Context context, String title, String body) {
        createChannel(context);
        Intent open = new Intent(context, MainActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        PendingIntent tap = PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_IMMUTABLE);
        int icon = context.getResources().getIdentifier("ic_notification", "drawable", context.getPackageName());
        // Id 0: the backend's notification ids start at 1.
        context.getSystemService(NotificationManager.class).notify(0, new Notification.Builder(context, CHANNEL)
                .setSmallIcon(icon)
                .setContentTitle(title)
                .setContentText(body)
                .setContentIntent(tap)
                .setAutoCancel(true)
                .build());
    }

    /** The website's page for a tapped notification; null when the intent is not one. */
    static String page(Intent intent) {
        if (intent == null || !intent.hasExtra(EXTRA_TYPE)) return null;
        String type = intent.getStringExtra(EXTRA_TYPE);
        // The activity is exported (launcher): only these two shapes reach the address.
        if (type == null || !type.matches("[a-z_]{1,50}")) type = "none";
        long id = Math.max(0, intent.getLongExtra(EXTRA_ID, 0));
        return BuildConfig.HOME + "/notification-log?open_type=" + type + "&open_id=" + id;
    }
}
