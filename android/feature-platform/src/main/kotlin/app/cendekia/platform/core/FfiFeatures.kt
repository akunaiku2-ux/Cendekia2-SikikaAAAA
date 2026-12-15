package app.cendekia.platform.core

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import app.cendekia.platform.download.DownloadRepository
import app.cendekia.platform.download.DownloadUi
import app.cendekia.platform.opportunity.OpportunityRepository
import app.cendekia.platform.opportunity.OpportunityUi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Kalender peluang (F44) lewat FFI. */
class FfiOpportunityRepository(private val context: Context) : OpportunityRepository {
    override suspend fun feeds(): Result<List<String>> = io { FfiCore.get(context).opportunityFeeds() }

    override suspend fun addFeed(url: String): Result<Unit> = io {
        FfiCore.get(context).opportunityAddFeed(url, url)
    }

    override suspend fun removeFeed(url: String): Result<Unit> = io {
        FfiCore.get(context).opportunityRemoveFeed(url)
    }

    override suspend fun refresh(url: String): Result<Int> = io {
        FfiCore.get(context).opportunityRefresh(url).toInt()
    }

    override suspend fun list(keyword: String, todayIso: String): Result<List<OpportunityUi>> = io {
        FfiCore.get(context).opportunityList(keyword, todayIso).map {
            OpportunityUi(it.title, it.url, it.deadline, it.followed)
        }
    }

    override suspend fun setFollowed(url: String, followed: Boolean): Result<Unit> = io {
        FfiCore.get(context).opportunitySetFollowed(url, followed)
    }

    private suspend fun <T> io(block: () -> T): Result<T> = withContext(Dispatchers.IO) { runCatching(block) }
}

/** Antrean unduhan (F45) lewat FFI. */
class FfiDownloadRepository(private val context: Context) : DownloadRepository {
    override suspend fun list(): Result<List<DownloadUi>> = io {
        FfiCore.get(context).downloadList().map {
            DownloadUi(
                id = it.id,
                name = it.destName,
                state = it.state,
                done = it.bytesDone.toLong(),
                total = it.bytesTotal?.toLong(),
                reason = it.reason,
            )
        }
    }

    override suspend fun enqueue(url: String, name: String): Result<String> = io {
        FfiCore.get(context).downloadEnqueue(url, name, null, MAX_DOWNLOAD_BYTES.toULong())
    }

    override suspend fun setPaused(id: String, paused: Boolean): Result<Unit> = io {
        FfiCore.get(context).downloadSetPaused(id, paused)
    }

    override suspend fun runNow(hour: Int, windowStart: Int, windowEnd: Int): Result<Int> = io {
        FfiCore.get(context).downloadRunNow(hour.toUInt(), windowStart.toUInt(), windowEnd.toUInt()).toInt()
    }

    private suspend fun <T> io(block: () -> T): Result<T> = withContext(Dispatchers.IO) { runCatching(block) }

    companion object {
        /** Batas ukuran satu unduhan: 200 MiB. */
        const val MAX_DOWNLOAD_BYTES = 200L * 1024 * 1024
    }
}

@Composable
fun ffiOpportunityRepository(): OpportunityRepository {
    val context = LocalContext.current
    return remember(context) { FfiOpportunityRepository(context.applicationContext) }
}

@Composable
fun ffiDownloadRepository(): DownloadRepository {
    val context = LocalContext.current
    return remember(context) { FfiDownloadRepository(context.applicationContext) }
}
