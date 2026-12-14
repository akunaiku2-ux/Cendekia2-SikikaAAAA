package app.cendekia.platform

import androidx.navigation.NavController
import androidx.navigation.NavGraphBuilder
import app.cendekia.contracts.BackgroundTasks
import app.cendekia.contracts.FeatureModule
import app.cendekia.contracts.Hub
import app.cendekia.contracts.HubEntry
import app.cendekia.contracts.PrimaryTab
import app.cendekia.contracts.SettingsSection
import app.cendekia.contracts.ServiceBundle

/** Modul platform (Agen 1): pengaturan, data, unduhan, dan indeks. Layarnya diisi di Gelombang 1–2. */
class PlatformModule : FeatureModule {
    override val id = "platform"
    override val primaryTab: PrimaryTab? = null

    override fun registerRoutes(builder: NavGraphBuilder, nav: NavController) = Unit

    override fun hubEntries(hub: Hub): List<HubEntry> = emptyList()

    override fun settingsSections(): List<SettingsSection> = emptyList()

    override fun registerTasks(tasks: BackgroundTasks) = Unit

    override fun services(): ServiceBundle = ServiceBundle()
}
