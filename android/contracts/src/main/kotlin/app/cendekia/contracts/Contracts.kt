package app.cendekia.contracts

import android.app.Activity
import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.navigation.NavController
import androidx.navigation.NavGraphBuilder
import androidx.work.CoroutineWorker

const val CONTRACT_VERSION = 1

/** Modul fitur. Tiap modul hanya bergantung pada :contracts dan :core-ui. */
interface FeatureModule {
    val id: String
    val primaryTab: PrimaryTab?
    fun registerRoutes(builder: NavGraphBuilder, nav: NavController)
    fun hubEntries(hub: Hub): List<HubEntry>
    fun settingsSections(): List<SettingsSection>
    fun registerTasks(tasks: BackgroundTasks)
    fun services(): ServiceBundle
}

data class PrimaryTab(val route: String, @StringRes val title: Int, val icon: ImageVector)

enum class Hub { Data, Write, Tools }

data class HubEntry(
    val id: String,
    @StringRes val title: Int,
    @StringRes val subtitle: Int?,
    val icon: ImageVector,
    val route: String,
    val order: Int,
)

data class SettingsSection(
    @StringRes val title: Int,
    val order: Int,
    val content: @Composable () -> Unit,
)

data class ServiceBundle(
    val library: LibraryActions? = null,
    val citation: CitationActions? = null,
    val translation: TranslationService? = null,
    val reading: ReadingActions? = null,
    val access: AccessActions? = null,
    val discovery: DiscoveryActions? = null,
)

/** Ringkasan rekaman untuk UI; data lengkap tetap di Rust. */
data class RecordUi(val id: String, val title: String, val year: Int?, val doi: String?)

data class CitedText(val text: String, val styleId: String)

interface LibraryActions {
    suspend fun save(record: RecordUi, collectionId: String? = null): Result<String>
    fun openItem(nav: NavController, itemId: String)
    fun openPdf(nav: NavController, fileRef: String)
}

interface CitationActions {
    suspend fun quickCite(record: RecordUi, styleId: String? = null): Result<CitedText>
}

interface TranslationService {
    suspend fun translate(text: String, from: String?, to: String): Result<String>
    suspend fun isModelReady(lang: String): Boolean
}

interface ReadingActions {
    fun openThreePass(nav: NavController, record: RecordUi)
}

interface AccessActions {
    suspend fun openFree(activity: Activity, record: RecordUi): Result<Unit>
    suspend fun openArchived(activity: Activity, url: String): Result<Unit>
}

interface DiscoveryActions {
    fun openRecord(nav: NavController, recordId: String)
    fun searchFor(nav: NavController, query: String)
}

data class TaskConstraints(val wifiOnly: Boolean = true, val requiresCharging: Boolean = false)

interface BackgroundTasks {
    fun periodic(id: String, everyHours: Long, constraints: TaskConstraints, worker: Class<out CoroutineWorker>)
    fun oneTime(id: String, constraints: TaskConstraints, worker: Class<out CoroutineWorker>)
}

enum class NotifChannel(val channelId: String) {
    Topic("topic"),
    Retraction("retraction"),
    Deadline("deadline"),
    Study("study"),
    Download("download"),
    Index("index"),
}

interface Notifier {
    fun notify(channel: NotifChannel, id: Int, title: String, text: String, deepLink: String? = null)
}
