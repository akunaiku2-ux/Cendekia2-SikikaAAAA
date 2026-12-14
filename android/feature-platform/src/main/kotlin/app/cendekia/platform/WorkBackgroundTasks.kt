package app.cendekia.platform

import android.content.Context
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequest
import androidx.work.PeriodicWorkRequest
import androidx.work.WorkManager
import androidx.work.CoroutineWorker
import app.cendekia.contracts.BackgroundTasks
import app.cendekia.contracts.TaskConstraints
import java.util.concurrent.TimeUnit

/** Implementasi `BackgroundTasks` di atas WorkManager. */
class WorkBackgroundTasks(context: Context) : BackgroundTasks {
    private val workManager = WorkManager.getInstance(context)

    override fun periodic(
        id: String,
        everyHours: Long,
        constraints: TaskConstraints,
        worker: Class<out CoroutineWorker>,
    ) {
        val request = PeriodicWorkRequest.Builder(worker, everyHours, TimeUnit.HOURS)
            .setConstraints(constraints.toWork())
            .build()
        workManager.enqueueUniquePeriodicWork(id, ExistingPeriodicWorkPolicy.UPDATE, request)
    }

    override fun oneTime(id: String, constraints: TaskConstraints, worker: Class<out CoroutineWorker>) {
        val request = OneTimeWorkRequest.Builder(worker)
            .setConstraints(constraints.toWork())
            .build()
        workManager.enqueueUniqueWork(id, ExistingWorkPolicy.KEEP, request)
    }

    private fun TaskConstraints.toWork(): Constraints = Constraints.Builder()
        .setRequiredNetworkType(if (wifiOnly) NetworkType.UNMETERED else NetworkType.CONNECTED)
        .setRequiresCharging(requiresCharging)
        .build()
}
