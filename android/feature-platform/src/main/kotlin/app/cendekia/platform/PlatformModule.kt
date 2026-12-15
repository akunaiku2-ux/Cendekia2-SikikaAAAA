package app.cendekia.platform

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.List
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Share
import androidx.navigation.NavController
import androidx.navigation.NavGraphBuilder
import androidx.navigation.compose.composable
import app.cendekia.contracts.BackgroundTasks
import app.cendekia.contracts.FeatureModule
import app.cendekia.contracts.Hub
import app.cendekia.contracts.HubEntry
import app.cendekia.contracts.PrimaryTab
import app.cendekia.contracts.SettingsSection
import app.cendekia.contracts.ServiceBundle
import app.cendekia.contracts.TaskConstraints
import app.cendekia.platform.glossary.GlossaryContent
import app.cendekia.platform.index.IndexContent
import app.cendekia.platform.download.DOWNLOAD_WORK_ID
import app.cendekia.platform.download.DownloadContent
import app.cendekia.platform.download.DownloadWorker
import app.cendekia.platform.keys.KeysContent
import app.cendekia.platform.map.MapContent
import app.cendekia.platform.opportunity.OpportunityContent
import app.cendekia.platform.privacy.PrivacyContent
import app.cendekia.platform.share.ShareContent

/** Modul platform (Agen 1): pengaturan, data, unduhan, dan indeks. Layar F33, F54, F56, dan F57 sudah ada. */
class PlatformModule : FeatureModule {
    override val id = "platform"
    override val primaryTab: PrimaryTab? = null

    override fun registerRoutes(builder: NavGraphBuilder, nav: NavController) {
        builder.composable(ROUTE_KEYS) { KeysContent() }
        builder.composable(ROUTE_GLOSSARY) { GlossaryContent() }
        builder.composable(ROUTE_INDEX) { IndexContent() }
        builder.composable(ROUTE_SHARE) { ShareContent() }
        builder.composable(ROUTE_PRIVACY) { PrivacyContent() }
        builder.composable(ROUTE_OPPORTUNITY) { OpportunityContent() }
        builder.composable(ROUTE_DOWNLOAD) { DownloadContent() }
        builder.composable(ROUTE_MAP) { MapContent() }
    }

    override fun hubEntries(hub: Hub): List<HubEntry> = when (hub) {
        Hub.Data -> listOf(
            HubEntry(
                id = "index",
                title = R.string.plat_hub_index_title,
                subtitle = R.string.plat_hub_index_subtitle,
                icon = Icons.Default.Info,
                route = ROUTE_INDEX,
                order = 20,
            ),
            HubEntry(
                id = "download",
                title = R.string.plat_hub_dl_title,
                subtitle = R.string.plat_hub_dl_subtitle,
                icon = Icons.Default.Refresh,
                route = ROUTE_DOWNLOAD,
                order = 40,
            ),
            HubEntry(
                id = "share",
                title = R.string.plat_hub_share_title,
                subtitle = R.string.plat_hub_share_subtitle,
                icon = Icons.Default.Share,
                route = ROUTE_SHARE,
                order = 30,
            ),
        )
        Hub.Tools -> listOf(
            HubEntry(
                id = "glossary",
                title = R.string.plat_hub_glossary_title,
                subtitle = R.string.plat_hub_glossary_subtitle,
                icon = Icons.Default.Edit,
                route = ROUTE_GLOSSARY,
                order = 10,
            ),
            HubEntry(
                id = "opportunity",
                title = R.string.plat_hub_opp_title,
                subtitle = R.string.plat_hub_opp_subtitle,
                icon = Icons.Default.List,
                route = ROUTE_OPPORTUNITY,
                order = 30,
            ),
            HubEntry(
                id = "map",
                title = R.string.plat_hub_map_title,
                subtitle = R.string.plat_hub_map_subtitle,
                icon = Icons.Default.Info,
                route = ROUTE_MAP,
                order = 40,
            ),
            HubEntry(
                id = "keys",
                title = R.string.plat_hub_keys_title,
                subtitle = R.string.plat_hub_keys_subtitle,
                icon = Icons.Default.Lock,
                route = ROUTE_KEYS,
                order = 20,
            ),
        )
        Hub.Write -> emptyList()
    }

    override fun settingsSections(): List<SettingsSection> = listOf(
        SettingsSection(title = R.string.plat_hub_keys_title, order = 10) { KeysContent() },
        SettingsSection(title = R.string.plat_hub_index_title, order = 20) { IndexContent() },
        SettingsSection(title = R.string.plat_privacy_title, order = 30) { PrivacyContent() },
    )

    override fun registerTasks(tasks: BackgroundTasks) {
        tasks.periodic(
            id = DOWNLOAD_WORK_ID,
            everyHours = 6,
            constraints = TaskConstraints(wifiOnly = true, requiresCharging = true),
            worker = DownloadWorker::class.java,
        )
    }

    override fun services(): ServiceBundle = ServiceBundle()

    private companion object {
        const val ROUTE_KEYS = "platform/keys"
        const val ROUTE_GLOSSARY = "platform/glossary"
        const val ROUTE_INDEX = "platform/index"
        const val ROUTE_SHARE = "platform/share"
        const val ROUTE_PRIVACY = "platform/privacy"
        const val ROUTE_OPPORTUNITY = "platform/opportunity"
        const val ROUTE_DOWNLOAD = "platform/download"
        const val ROUTE_MAP = "platform/map"
    }
}
