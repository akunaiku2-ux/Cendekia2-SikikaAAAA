package app.cendekia.platform.opportunity

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.provider.CalendarContract
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.cendekia.platform.R
import app.cendekia.platform.core.ffiOpportunityRepository
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.ZoneOffset

data class OpportunityUi(val title: String, val url: String, val deadline: String?, val followed: Boolean)

interface OpportunityRepository {
    suspend fun feeds(): Result<List<String>>
    suspend fun addFeed(url: String): Result<Unit>
    suspend fun removeFeed(url: String): Result<Unit>
    suspend fun refresh(url: String): Result<Int>
    suspend fun list(keyword: String, todayIso: String): Result<List<OpportunityUi>>
    suspend fun setFollowed(url: String, followed: Boolean): Result<Unit>
}

/** Kalender peluang (F44): umpan RSS/Atom buatan pengguna, tenggat, ikuti, dan tambah ke Kalender. */
@Composable
fun OpportunityContent(repo: OpportunityRepository = ffiOpportunityRepository()) {
    val context = LocalContext.current
    val uriHandler = LocalUriHandler.current
    val scope = rememberCoroutineScope()
    var keyword by remember { mutableStateOf("") }
    var newFeed by remember { mutableStateOf("") }
    var feeds by remember { mutableStateOf<List<String>>(emptyList()) }
    var opportunities by remember { mutableStateOf<List<OpportunityUi>>(emptyList()) }
    var status by remember { mutableStateOf<String?>(null) }

    fun reloadItems(kw: String) {
        scope.launch {
            opportunities = repo.list(kw, LocalDate.now().toString()).getOrDefault(emptyList())
        }
    }
    fun reloadFeeds() {
        scope.launch { feeds = repo.feeds().getOrDefault(emptyList()) }
    }
    LaunchedEffect(repo) {
        reloadFeeds()
        reloadItems("")
    }

    LazyColumn(
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            Text(stringResource(R.string.plat_opp_intro), style = MaterialTheme.typography.bodyMedium)
        }
        item {
            Column {
                OutlinedTextField(
                    value = newFeed,
                    onValueChange = { newFeed = it },
                    label = { Text(stringResource(R.string.plat_opp_feed_url)) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                Button(
                    enabled = newFeed.isNotBlank(),
                    onClick = {
                        val url = newFeed.trim()
                        if (!url.startsWith("https://")) {
                            status = context.getString(R.string.plat_opp_https_only)
                            return@Button
                        }
                        scope.launch {
                            repo.addFeed(url).fold(
                                onSuccess = {
                                    newFeed = ""
                                    status = context.getString(R.string.plat_opp_added)
                                    reloadFeeds()
                                    reloadItems(keyword)
                                },
                                onFailure = { status = context.getString(R.string.plat_opp_error) },
                            )
                        }
                    },
                ) { Text(stringResource(R.string.plat_opp_add)) }
            }
        }
        item {
            Text(stringResource(R.string.plat_opp_feeds), style = MaterialTheme.typography.titleSmall)
        }
        if (feeds.isEmpty()) {
            item { Text(stringResource(R.string.plat_opp_feeds_empty), style = MaterialTheme.typography.bodyMedium) }
        }
        items(feeds) { url ->
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Text(url, style = MaterialTheme.typography.bodySmall, modifier = Modifier.weight(1f))
                TextButton(onClick = {
                    scope.launch {
                        repo.removeFeed(url)
                        reloadFeeds()
                        reloadItems(keyword)
                    }
                }) { Text(stringResource(R.string.plat_opp_remove)) }
            }
        }
        item {
            OutlinedButton(
                enabled = feeds.isNotEmpty(),
                onClick = {
                    scope.launch {
                        var total = 0
                        var failed = 0
                        feeds.forEach { url ->
                            repo.refresh(url).fold(onSuccess = { total += it }, onFailure = { failed++ })
                        }
                        status = context.getString(R.string.plat_opp_refreshed, total, feeds.size) +
                            if (failed > 0) " " + context.getString(R.string.plat_opp_refresh_failed) else ""
                        reloadItems(keyword)
                    }
                },
            ) { Text(stringResource(R.string.plat_opp_refresh)) }
        }
        item {
            OutlinedTextField(
                value = keyword,
                onValueChange = {
                    keyword = it
                    reloadItems(it)
                },
                label = { Text(stringResource(R.string.plat_opp_keyword)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
        }
        if (opportunities.isEmpty()) {
            item { Text(stringResource(R.string.plat_opp_empty), style = MaterialTheme.typography.bodyMedium) }
        }
        items(opportunities, key = { it.url }) { opp ->
            Column(modifier = Modifier.fillMaxWidth()) {
                Text(opp.title, style = MaterialTheme.typography.titleSmall)
                Text(
                    text = opp.deadline?.let { stringResource(R.string.plat_opp_deadline, it) }
                        ?: stringResource(R.string.plat_opp_no_deadline),
                    style = MaterialTheme.typography.bodySmall,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    TextButton(
                        enabled = opp.url.startsWith("https://"),
                        onClick = { uriHandler.openUri(opp.url) },
                    ) { Text(stringResource(R.string.plat_opp_open)) }
                    if (opp.deadline != null) {
                        TextButton(onClick = {
                            status = if (addToCalendar(context, opp.title, opp.deadline)) {
                                null
                            } else {
                                context.getString(R.string.plat_opp_no_calendar)
                            }
                        }) { Text(stringResource(R.string.plat_opp_calendar)) }
                    }
                    TextButton(onClick = {
                        scope.launch {
                            repo.setFollowed(opp.url, !opp.followed)
                            reloadItems(keyword)
                        }
                    }) {
                        Text(
                            stringResource(
                                if (opp.followed) R.string.plat_opp_unfollow else R.string.plat_opp_follow,
                            ),
                        )
                    }
                }
            }
        }
        status?.let { message ->
            item { Text(message, style = MaterialTheme.typography.bodyMedium) }
        }
    }
}

/** Membuka aplikasi kalender dengan acara seharian pada tenggat (YYYY-MM-DD, UTC). */
private fun addToCalendar(context: Context, title: String, deadlineIso: String): Boolean {
    val millis = runCatching {
        LocalDate.parse(deadlineIso).atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()
    }.getOrNull() ?: return false
    val intent = Intent(Intent.ACTION_INSERT)
        .setData(CalendarContract.Events.CONTENT_URI)
        .putExtra(CalendarContract.Events.TITLE, title)
        .putExtra(CalendarContract.EXTRA_EVENT_ALL_DAY, true)
        .putExtra(CalendarContract.EXTRA_EVENT_BEGIN_TIME, millis)
        .putExtra(CalendarContract.EXTRA_EVENT_END_TIME, millis)
    return try {
        context.startActivity(intent)
        true
    } catch (_: ActivityNotFoundException) {
        false
    }
}
