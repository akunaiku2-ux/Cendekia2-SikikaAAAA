package app.cendekia.discovery

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Warning
import androidx.navigation.NavController
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavType
import androidx.navigation.compose.composable
import androidx.navigation.navArgument
import app.cendekia.contracts.BackgroundTasks
import app.cendekia.contracts.FeatureModule
import app.cendekia.contracts.Hub
import app.cendekia.contracts.HubEntry
import app.cendekia.contracts.PrimaryTab
import app.cendekia.contracts.ServiceBundle
import app.cendekia.contracts.SettingsSection
import app.cendekia.contracts.TaskConstraints
import app.cendekia.discovery.data.DiscoveryRepository
import app.cendekia.discovery.data.UnwiredDiscoveryRepository
import app.cendekia.discovery.ui.AlertSettings
import app.cendekia.discovery.ui.AlertsScreen
import app.cendekia.discovery.ui.CampusSettings
import app.cendekia.discovery.ui.CitationContextScreen
import app.cendekia.discovery.ui.CitationMapScreen
import app.cendekia.discovery.ui.ClaimScreen
import app.cendekia.discovery.ui.DataSearchScreen
import app.cendekia.discovery.ui.DeadLinksScreen
import app.cendekia.discovery.ui.GapScreen
import app.cendekia.discovery.ui.JournalScreen
import app.cendekia.discovery.ui.NoveltyScreen
import app.cendekia.discovery.ui.RecordScreen
import app.cendekia.discovery.ui.RegulationScreen
import app.cendekia.discovery.ui.SearchScreen
import app.cendekia.discovery.ui.SourcesSettings
import app.cendekia.discovery.ui.SupervisorScreen
import app.cendekia.discovery.ui.TraceScreen
import app.cendekia.discovery.ui.WikiScreen

/**
 * Modul penemuan (Agen 2): tab Cari, detail rekaman, entri hub Data/Tulis/Alat, bagian
 * Pengaturan, tugas latar F43/F11, dan `AccessActions`/`DiscoveryActions`.
 *
 * [repository] dan [externalServices] disuntikkan oleh composition root (`:app`). Selama
 * `ffi_discovery.rs` belum tersedia, `AppGraph` memakai [UnwiredDiscoveryRepository] dan
 * `ServiceBundle()`; semua layar menampilkan pesan "belum tersambung" tanpa crash.
 */
class DiscoveryModule(
    repository: DiscoveryRepository = UnwiredDiscoveryRepository,
    private val externalServices: ServiceBundle = ServiceBundle(),
) : FeatureModule {
    private val repo: DiscoveryRepository = repository.also { DiscoveryRuntime.repository = it }

    override val id = "discovery"
    override val primaryTab = PrimaryTab(
        route = DiscoveryRoutes.HOME,
        title = R.string.disc_tab_search,
        icon = Icons.Default.Search,
    )

    override fun registerRoutes(builder: NavGraphBuilder, nav: NavController) {
        builder.composable(DiscoveryRoutes.HOME) { SearchScreen(repo, nav) }
        builder.composable(
            route = DiscoveryRoutes.RECORD,
            arguments = listOf(navArgument("id") { type = NavType.StringType }),
        ) { entry ->
            RecordScreen(
                recordId = entry.arguments?.getString("id").orEmpty(),
                repo = repo,
                nav = nav,
                services = externalServices,
            )
        }
        builder.composable(
            route = DiscoveryRoutes.CITATION_MAP,
            arguments = listOf(navArgument("id") { type = NavType.StringType }),
        ) { entry ->
            CitationMapScreen(repo, nav, entry.arguments?.getString("id").orEmpty())
        }
        builder.composable(
            route = DiscoveryRoutes.CITATION_CONTEXT,
            arguments = listOf(navArgument("id") { type = NavType.StringType }),
        ) { entry ->
            CitationContextScreen(repo, nav, entry.arguments?.getString("id").orEmpty())
        }
        builder.composable(DiscoveryRoutes.DATA_SEARCH) { DataSearchScreen(repo, nav) }
        builder.composable(DiscoveryRoutes.CLAIM) { ClaimScreen(repo, nav) }
        builder.composable(DiscoveryRoutes.TRACE) { TraceScreen(repo, nav) }
        builder.composable(DiscoveryRoutes.GAP) { GapScreen(repo, nav) }
        builder.composable(DiscoveryRoutes.NOVELTY) { NoveltyScreen(repo, nav) }
        builder.composable(DiscoveryRoutes.SUPERVISOR) { SupervisorScreen(repo, nav) }
        builder.composable(DiscoveryRoutes.JOURNAL) { JournalScreen(repo, nav) }
        builder.composable(DiscoveryRoutes.ALERTS) { AlertsScreen(repo, nav) }
        builder.composable(DiscoveryRoutes.DEADLINKS) { DeadLinksScreen(repo, nav) }
        builder.composable(DiscoveryRoutes.WIKI) { WikiScreen(repo, nav) }
        builder.composable(DiscoveryRoutes.REGULATION) { RegulationScreen(nav) }
    }

    override fun hubEntries(hub: Hub): List<HubEntry> = when (hub) {
        Hub.Data -> listOf(
            HubEntry(
                id = "discovery/data-search",
                title = R.string.disc_hub_data_search_title,
                subtitle = R.string.disc_hub_data_search_sub,
                icon = Icons.Default.Info,
                route = DiscoveryRoutes.DATA_SEARCH,
                order = 10,
            ),
            HubEntry(
                id = "discovery/claim",
                title = R.string.disc_hub_claim_title,
                subtitle = R.string.disc_hub_claim_sub,
                icon = Icons.Default.Search,
                route = DiscoveryRoutes.CLAIM,
                order = 11,
            ),
            HubEntry(
                id = "discovery/trace",
                title = R.string.disc_hub_trace_title,
                subtitle = R.string.disc_hub_trace_sub,
                icon = Icons.Default.Search,
                route = DiscoveryRoutes.TRACE,
                order = 12,
            ),
        )
        Hub.Write -> listOf(
            HubEntry(
                id = "discovery/gap",
                title = R.string.disc_hub_gap_title,
                subtitle = R.string.disc_hub_gap_sub,
                icon = Icons.Default.Edit,
                route = DiscoveryRoutes.GAP,
                order = 10,
            ),
            HubEntry(
                id = "discovery/novelty",
                title = R.string.disc_hub_novelty_title,
                subtitle = R.string.disc_hub_novelty_sub,
                icon = Icons.Default.Edit,
                route = DiscoveryRoutes.NOVELTY,
                order = 11,
            ),
            HubEntry(
                id = "discovery/supervisor",
                title = R.string.disc_hub_supervisor_title,
                subtitle = R.string.disc_hub_supervisor_sub,
                icon = Icons.Default.Edit,
                route = DiscoveryRoutes.SUPERVISOR,
                order = 12,
            ),
        )
        Hub.Tools -> listOf(
            HubEntry(
                id = "discovery/journal",
                title = R.string.disc_hub_journal_title,
                subtitle = R.string.disc_hub_journal_sub,
                icon = Icons.Default.Build,
                route = DiscoveryRoutes.JOURNAL,
                order = 10,
            ),
            HubEntry(
                id = "discovery/alerts",
                title = R.string.disc_hub_alerts_title,
                subtitle = R.string.disc_hub_alerts_sub,
                icon = Icons.Default.Warning,
                route = DiscoveryRoutes.ALERTS,
                order = 11,
            ),
            HubEntry(
                id = "discovery/deadlinks",
                title = R.string.disc_hub_deadlinks_title,
                subtitle = R.string.disc_hub_deadlinks_sub,
                icon = Icons.Default.Warning,
                route = DiscoveryRoutes.DEADLINKS,
                order = 12,
            ),
            HubEntry(
                id = "discovery/wiki",
                title = R.string.disc_hub_wiki_title,
                subtitle = R.string.disc_hub_wiki_sub,
                icon = Icons.Default.Search,
                route = DiscoveryRoutes.WIKI,
                order = 13,
            ),
            HubEntry(
                id = "discovery/regulation",
                title = R.string.disc_hub_regulation_title,
                subtitle = R.string.disc_hub_regulation_sub,
                icon = Icons.Default.Search,
                route = DiscoveryRoutes.REGULATION,
                order = 14,
            ),
        )
    }

    override fun settingsSections(): List<SettingsSection> = listOf(
        SettingsSection(title = R.string.disc_settings_sources_title, order = 40) { SourcesSettings(repo) },
        SettingsSection(title = R.string.disc_settings_campus_title, order = 41) { CampusSettings(repo) },
        SettingsSection(title = R.string.disc_settings_alert_title, order = 42) { AlertSettings(repo) },
    )

    override fun registerTasks(tasks: BackgroundTasks) {
        tasks.periodic(
            id = ALERT_WORK_ID,
            everyHours = 12,
            constraints = TaskConstraints(wifiOnly = true, requiresCharging = false),
            worker = AlertsWorker::class.java,
        )
        tasks.periodic(
            id = LINK_WORK_ID,
            everyHours = 168,
            constraints = TaskConstraints(wifiOnly = true, requiresCharging = false),
            worker = LinkCheckWorker::class.java,
        )
    }

    override fun services(): ServiceBundle = externalServices.copy(
        access = DiscoveryAccessActions(repo),
        discovery = DiscoveryActionsImpl(),
    )
}
