package id.co.ramaputra.dms;

import android.app.job.JobParameters;
import android.app.job.JobService;

/** Runs {@link Push#fetch} on its own thread, as a job service runs on the main one. */
public final class PushJob extends JobService {
    private Thread worker;

    @Override public boolean onStartJob(JobParameters parameters) {
        worker = new Thread(() -> {
            // The thread holds the parameters until the job is reported finished.
            Push.fetch(getApplicationContext(), parameters);
            if (!Thread.currentThread().isInterrupted()) jobFinished(parameters, false);
        }, "push");
        worker.start();
        return true;
    }

    @Override public boolean onStopJob(JobParameters parameters) {
        if (worker != null) worker.interrupt();
        // The next period tries again.
        return false;
    }
}
