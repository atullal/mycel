package com.atullal.mycel.nativeapp;

import android.app.job.JobParameters;
import android.app.job.JobService;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;

public final class WakeJob extends JobService {
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private Future<?> running;

    @Override
    public boolean onStartJob(JobParameters p) {
        running =
                worker.submit(
                        () -> {
                            boolean retry = false;
                            try {
                                WakeDelivery.work(this);
                            } catch (Exception e) {
                                retry = true;
                            }
                            if (!Thread.currentThread().isInterrupted()) jobFinished(p, retry);
                        });
        return true;
    }

    @Override
    public boolean onStopJob(JobParameters p) {
        if (running != null) running.cancel(true);
        return true;
    }

    @Override
    public void onDestroy() {
        worker.shutdownNow();
        super.onDestroy();
    }
}
