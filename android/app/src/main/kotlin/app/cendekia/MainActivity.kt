package app.cendekia

import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.navigation.NavController
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import androidx.navigation.findStartDestination
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Info
import app.cendekia.contracts.Hub
import app.cendekia.contracts.HubEntry
import app.cendekia.coreui.components.HubItem
import app.cendekia.coreui.components.HubList
import app.cendekia.coreui.theme.CendekiaTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val graph = (application as CendekiaApp).graph
        setContent {
            CendekiaTheme {
                CendekiaScaffold(graph, intent?.data)
            }
        }
    }
}

private data class AppTab(
    val route: String,
    @StringRes val title: Int,
    val icon: ImageVector,
)

private fun hubRoute(hub: Hub) = "hub/${hub.name.lowercase()}"

private fun hubIcon(hub: Hub): ImageVector = when (hub) {
    Hub.Data -> Icons.Default.Info
    Hub.Write -> Icons.Default.Edit
    Hub.Tools -> Icons.Default.Build
}

@Composable
private fun CendekiaScaffold(graph: AppGraph, deepLink: Uri?) {
    val nav = rememberNavController()
    val discovery = graph.modules.first { it.id == "discovery" }.primaryTab
    val library = graph.modules.first { it.id == "library" }.primaryTab
    requireNotNull(discovery) { "discovery module must expose a primary tab" }
    requireNotNull(library) { "library module must expose a primary tab" }

    val tabs = listOf(
        AppTab(discovery.route, discovery.title, discovery.icon),
        AppTab(hubRoute(Hub.Data), R.string.app_tab_data, hubIcon(Hub.Data)),
        AppTab(library.route, library.title, library.icon),
        AppTab(hubRoute(Hub.Write), R.string.app_tab_write, hubIcon(Hub.Write)),
        AppTab(hubRoute(Hub.Tools), R.string.app_tab_tools, hubIcon(Hub.Tools)),
    )

    LaunchedEffect(deepLink) {
        val target = deepLink?.let { "${it.host.orEmpty()}${it.path.orEmpty()}" }
        if (!target.isNullOrBlank()) {
            runCatching { nav.navigate(target) }
        }
    }

    val entry by nav.currentBackStackEntryAsState()
    val current = entry?.destination?.route

    Scaffold(
        bottomBar = {
            NavigationBar {
                tabs.forEach { tab ->
                    NavigationBarItem(
                        selected = current == tab.route,
                        onClick = {
                            nav.navigate(tab.route) {
                                popUpTo(nav.graph.findStartDestination().id) { saveState = true }
                                launchSingleTop = true
                                restoreState = true
                            }
                        },
                        icon = { Icon(tab.icon, contentDescription = null) },
                        label = { Text(stringResource(tab.title)) },
                    )
                }
            }
        },
    ) { padding ->
        NavHost(
            navController = nav,
            startDestination = tabs.first().route,
            modifier = Modifier.padding(padding),
        ) {
            graph.modules.forEach { it.registerRoutes(this, nav) }
            Hub.entries.forEach { hub ->
                composable(hubRoute(hub)) { HubScreen(graph, hub, nav) }
            }
        }
    }
}

@Composable
private fun HubScreen(graph: AppGraph, hub: Hub, nav: NavController) {
    val entries: List<HubEntry> = graph.modules
        .flatMap { it.hubEntries(hub) }
        .sortedBy { it.order }
    val items = entries.map { entry ->
        HubItem(
            key = entry.id,
            title = entry.title,
            subtitle = entry.subtitle,
            icon = entry.icon,
            onOpen = { nav.navigate(entry.route) },
        )
    }
    HubList(items = items, emptyText = stringResource(R.string.app_hub_empty))
}
