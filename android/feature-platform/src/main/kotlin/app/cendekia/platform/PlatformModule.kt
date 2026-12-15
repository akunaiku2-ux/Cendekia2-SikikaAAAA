package app.cendekia.platform

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Lock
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
import app.cendekia.platform.keys.KeysContent

/** Modul platform (Agen 1): pengaturan, data, unduhan, dan indeks. Layar kunci (F57) sudah ada. */
class PlatformModule : FeatureModule {
    override val id = "platform"
    override val primaryTab: PrimaryTab? = null

    override fun registerRoutes(builder: NavGraphBuilder, nav: NavController) {
        builder.composable(ROUTE_KEYS) { KeysContent() }
    }

    override fun hubEntries(hub: Hub): List<HubEntry> =
        if (hub == Hub.Tools) {
            listOf(
                HubEntry(
                    id = "keys",
                    title = R.string.plat_hub_keys_title,
                    subtitle = R.string.plat_hub_keys_subtitle,
                    icon = Icons.Default.Lock,
                    route = ROUTE_KEYS,
                    order = 10,
                ),
            )
        } else {
            emptyList()
        }

    override fun settingsSections(): List<SettingsSection> = listOf(
        SettingsSection(title = R.string.plat_hub_keys_title, order = 10) { KeysContent() },
    )

    override fun registerTasks(tasks: BackgroundTasks) = Unit

    override fun services(): ServiceBundle = ServiceBundle()

    private companion object {
        const val ROUTE_KEYS = "platform/keys"
    }
}
