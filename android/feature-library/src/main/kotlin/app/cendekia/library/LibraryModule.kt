package app.cendekia.library

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.navigation.NavController
import androidx.navigation.NavGraphBuilder
import androidx.navigation.compose.composable
import app.cendekia.contracts.BackgroundTasks
import app.cendekia.contracts.FeatureModule
import app.cendekia.contracts.Hub
import app.cendekia.contracts.HubEntry
import app.cendekia.contracts.LibraryActions
import app.cendekia.contracts.PrimaryTab
import app.cendekia.contracts.RecordUi
import app.cendekia.contracts.ServiceBundle
import app.cendekia.contracts.SettingsSection
import kotlinx.coroutines.launch

class LibraryModule(
    private val serviceBundle: ServiceBundle = ServiceBundle(),
) : FeatureModule {
    override val id = "library"
    override val primaryTab = PrimaryTab(
        route = "library/home",
        title = R.string.lib_tab_library,
        icon = Icons.AutoMirrored.Filled.List,
    )

    override fun registerRoutes(builder: NavGraphBuilder, nav: NavController) {
        builder.composable(primaryTab.route) { LibraryHome(serviceBundle.library) }
    }

    override fun hubEntries(hub: Hub): List<HubEntry> = when (hub) {
        Hub.Tools -> listOf(
            HubEntry(
                id = "library/add-reference",
                title = R.string.lib_add_reference,
                subtitle = R.string.lib_add_reference_subtitle,
                icon = Icons.AutoMirrored.Filled.List,
                route = primaryTab.route,
                order = 10,
            ),
        )
        else -> emptyList()
    }

    override fun settingsSections(): List<SettingsSection> = emptyList()

    override fun registerTasks(tasks: BackgroundTasks) = Unit

    override fun services(): ServiceBundle = serviceBundle
}

@Composable
private fun LibraryHome(actions: LibraryActions?) {
    var title by remember { mutableStateOf("") }
    var year by remember { mutableStateOf("") }
    var doi by remember { mutableStateOf("") }
    var feedback by remember { mutableStateOf("") }
    val scope = rememberCoroutineScope()
    val context = LocalContext.current

    Column(
        modifier = Modifier.fillMaxSize().padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Text(stringResource(R.string.lib_tab_library), style = MaterialTheme.typography.headlineMedium)
        Card(Modifier.fillMaxWidth()) {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(stringResource(R.string.lib_add_reference), style = MaterialTheme.typography.titleMedium)
                OutlinedTextField(
                    value = title,
                    onValueChange = { title = it },
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text(stringResource(R.string.lib_title)) },
                    singleLine = true,
                )
                OutlinedTextField(
                    value = year,
                    onValueChange = { year = it.filter(Char::isDigit).take(4) },
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text(stringResource(R.string.lib_year_optional)) },
                    singleLine = true,
                )
                OutlinedTextField(
                    value = doi,
                    onValueChange = { doi = it.trim() },
                    modifier = Modifier.fillMaxWidth(),
                    label = { Text(stringResource(R.string.lib_doi_optional)) },
                    singleLine = true,
                )
                Button(
                    onClick = {
                        val service = actions ?: return@Button
                        val parsedYear = year.toIntOrNull()
                        scope.launch {
                            service.save(RecordUi(id = "", title = title.trim(), year = parsedYear, doi = doi.trim().ifEmpty { null }))
                                .fold(
                                    onSuccess = { feedback = context.getString(R.string.lib_saved) },
                                    onFailure = { feedback = context.getString(R.string.lib_save_failed) },
                                )
                        }
                    },
                    enabled = actions != null && title.isNotBlank(),
                ) {
                    Text(stringResource(R.string.lib_save_reference))
                }
                if (actions == null) {
                    Text(stringResource(R.string.lib_service_unavailable), color = MaterialTheme.colorScheme.error)
                }
                if (feedback.isNotEmpty()) Text(feedback)
            }
        }
    }
}
