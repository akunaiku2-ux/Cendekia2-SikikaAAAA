package app.cendekia

import android.app.Application
import app.cendekia.contracts.FeatureModule
import app.cendekia.discovery.DiscoveryModule
import app.cendekia.library.LibraryModule
import app.cendekia.platform.PlatformModule
import app.cendekia.platform.WorkBackgroundTasks

class CendekiaApp : Application() {
    val graph: AppGraph by lazy { AppGraph.create(this) }
}

/** Composition root Kotlin: membuat modul fitur dan mendaftarkan tugas latar belakang. */
class AppGraph private constructor(val modules: List<FeatureModule>) {
    companion object {
        fun create(app: Application): AppGraph {
            val tasks = WorkBackgroundTasks(app)
            val modules: List<FeatureModule> = listOf(
                PlatformModule(),
                DiscoveryModule(),
                LibraryModule(),
            )
            modules.forEach { it.registerTasks(tasks) }
            return AppGraph(modules)
        }
    }
}
