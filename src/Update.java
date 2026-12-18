package id.co.ramaputra.dms;

import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;

/**
 * Updates without a store (the desktop app has its own, desktop/src/update.rs). The page asks through the bridge whether a
 * newer release exists ("update-check") and, when the person agrees, for it to be installed ("update-install"); the words and
 * the dialog are the website's. The release workflow publishes latest.json beside the APK, with its SHA-256: the app reads it
 * from the latest release, downloads the APK, checks the hash and hands it to the system's installer, which checks that it is
 * signed with the same key as this app and asks the person to confirm.
 */
final class Update {
    private static final String BASE = "https://github.com/" + BuildConfig.RELEASE_REPO + "/releases/latest/download/";
    private static final String APK = "distributor-ramaputra.apk";
    private static final int TIMEOUT_MS = 20_000;
    private static final int MAX_MANIFEST = 256 * 1024;
    private static final long MAX_PACKAGE = 256L * 1024 * 1024;

    private Update() {}

    /** What the page is told; the state is one of available, current, installing, permission, error. */
    private static JSONObject state(String state) {
        try {
            return new JSONObject().put("state", state);
        } catch (JSONException e) {
            throw new IllegalStateException(e);
        }
    }

    private static JSONObject manifest() throws IOException, JSONException {
        HttpURLConnection connection = open(BASE + "latest.json");
        try (InputStream input = connection.getInputStream()) {
            ByteArrayOutputStream bytes = new ByteArrayOutputStream();
            byte[] chunk = new byte[4096];
            int count;
            while ((count = input.read(chunk)) != -1) {
                if (bytes.size() + count > MAX_MANIFEST) throw new IOException("Answer too large");
                bytes.write(chunk, 0, count);
            }
            return new JSONObject(bytes.toString("UTF-8"));
        } finally {
            connection.disconnect();
        }
    }

    private static HttpURLConnection open(String address) throws IOException {
        HttpURLConnection connection = (HttpURLConnection) new URL(address).openConnection();
        // A release download is answered by a redirect to the host that stores the file.
        connection.setInstanceFollowRedirects(true);
        connection.setConnectTimeout(TIMEOUT_MS);
        connection.setReadTimeout(TIMEOUT_MS);
        connection.setUseCaches(false);
        return connection;
    }

    /** "update-check": available (with the version), current, or error (offline, or no manifest). */
    static JSONObject check() {
        try {
            JSONObject manifest = manifest();
            if (manifest.getInt("versionCode") <= BuildConfig.VERSION_CODE) return state("current");
            return state("available").put("version", manifest.getString("version"));
        } catch (IOException | JSONException | RuntimeException e) {
            return state("error");
        }
    }

    /**
     * "update-install", off the main thread: downloads, checks the hash and gives the APK to the installer. The system then
     * asks the person to confirm (UpdateReceiver) and restarts the app. "permission" means this app may not install packages
     * yet: its settings page for that opens, and the person asks again.
     */
    static JSONObject install(Context context) {
        try {
            JSONObject manifest = manifest();
            if (manifest.getInt("versionCode") <= BuildConfig.VERSION_CODE) return state("current");
            if (!context.getPackageManager().canRequestPackageInstalls()) {
                context.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:" + context.getPackageName())).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                return state("permission");
            }
            String hash = manifest.getJSONObject("assets").getJSONObject(APK).getString("sha256");
            File apk = download(context, hash);
            commit(context, apk);
            return state("installing");
        } catch (IOException | JSONException | RuntimeException e) {
            return state("error");
        }
    }

    private static File download(Context context, String hash) throws IOException {
        File folder = new File(context.getCacheDir(), "update");
        if (!folder.isDirectory() && !folder.mkdirs()) throw new IOException("No folder for the update");
        File apk = new File(folder, APK);
        MessageDigest digest;
        try {
            digest = MessageDigest.getInstance("SHA-256");
        } catch (NoSuchAlgorithmException e) {
            throw new IOException(e);
        }
        HttpURLConnection connection = open(BASE + APK);
        try (InputStream input = connection.getInputStream(); OutputStream output = new FileOutputStream(apk)) {
            byte[] chunk = new byte[64 * 1024];
            long total = 0;
            int count;
            while ((count = input.read(chunk)) != -1) {
                total += count;
                if (total > MAX_PACKAGE) throw new IOException("Package too large");
                digest.update(chunk, 0, count);
                output.write(chunk, 0, count);
            }
        } finally {
            connection.disconnect();
        }
        StringBuilder sum = new StringBuilder();
        for (byte value : digest.digest()) sum.append(String.format("%02x", value));
        if (!sum.toString().equalsIgnoreCase(hash)) {
            apk.delete();
            throw new IOException("The package does not match its checksum");
        }
        return apk;
    }

    private static void commit(Context context, File apk) throws IOException {
        PackageInstaller installer = context.getPackageManager().getPackageInstaller();
        PackageInstaller.SessionParams params = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        // Where the system allows it for an update, without asking again.
        if (Build.VERSION.SDK_INT >= 31) params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
        int id = installer.createSession(params);
        try (PackageInstaller.Session session = installer.openSession(id)) {
            try (InputStream input = new java.io.FileInputStream(apk);
                 OutputStream output = session.openWrite("update.apk", 0, apk.length())) {
                byte[] chunk = new byte[64 * 1024];
                int count;
                while ((count = input.read(chunk)) != -1) output.write(chunk, 0, count);
                session.fsync(output);
            }
            // The installer adds to this intent, so it must be mutable.
            PendingIntent result = PendingIntent.getBroadcast(context, id,
                    new Intent(context, UpdateReceiver.class).setPackage(context.getPackageName()),
                    PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_MUTABLE);
            session.commit(result.getIntentSender());
        }
    }
}
