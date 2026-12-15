package app.cendekia.platform.map

import android.content.Context
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.cendekia.platform.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min

/** Berkas batas wilayah ADM2 (geoBoundaries) yang dibundel dari `data/` saat build. */
const val GEO_ASSET = "geo/geoBoundaries-IDN-ADM2_simplified.geojson"

/** Satu wilayah: nama dan cincin koordinat `lon, lat, lon, lat, …` dalam derajat. */
class RegionShape(val name: String, val rings: List<DoubleArray>)

/** Jalur wilayah yang sudah diproyeksikan ke kotak `width × height` (sisi terpanjang = 1). */
class MapPaths(val paths: List<Path>, val width: Float, val height: Float, val count: Int)

/** Membaca FeatureCollection geoBoundaries. Hanya `Polygon` dan `MultiPolygon` yang dipakai. */
fun parseRegions(json: String): List<RegionShape> {
    val features = JSONObject(json).getJSONArray("features")
    val out = ArrayList<RegionShape>(features.length())
    for (i in 0 until features.length()) {
        val feature = features.getJSONObject(i)
        val name = feature.getJSONObject("properties").optString("shapeName")
        val geometry = feature.getJSONObject("geometry")
        val polygons: JSONArray = when (geometry.getString("type")) {
            "Polygon" -> JSONArray().put(geometry.getJSONArray("coordinates"))
            "MultiPolygon" -> geometry.getJSONArray("coordinates")
            else -> continue
        }
        val rings = ArrayList<DoubleArray>()
        for (p in 0 until polygons.length()) {
            val poly = polygons.getJSONArray(p)
            for (r in 0 until poly.length()) {
                val ring = poly.getJSONArray(r)
                val coords = DoubleArray(ring.length() * 2)
                for (k in 0 until ring.length()) {
                    val point = ring.getJSONArray(k)
                    coords[2 * k] = point.getDouble(0)
                    coords[2 * k + 1] = point.getDouble(1)
                }
                rings.add(coords)
            }
        }
        out.add(RegionShape(name, rings))
    }
    return out
}

/**
 * Proyeksi ekuirektangular dengan koreksi kosinus lintang tengah. Hasilnya dinormalisasi
 * sehingga sisi terpanjang bernilai 1, dan sumbu y menurun ke bawah seperti layar.
 */
fun buildMapPaths(regions: List<RegionShape>): MapPaths {
    if (regions.isEmpty()) return MapPaths(emptyList(), 1f, 1f, 0)
    var minLon = Double.MAX_VALUE
    var maxLon = -Double.MAX_VALUE
    var minLat = Double.MAX_VALUE
    var maxLat = -Double.MAX_VALUE
    for (region in regions) for (ring in region.rings) {
        var i = 0
        while (i < ring.size) {
            minLon = min(minLon, ring[i])
            maxLon = max(maxLon, ring[i])
            minLat = min(minLat, ring[i + 1])
            maxLat = max(maxLat, ring[i + 1])
            i += 2
        }
    }
    val cosLat = cos(Math.toRadians((minLat + maxLat) / 2))
    val spanX = (maxLon - minLon) * cosLat
    val spanY = maxLat - minLat
    val scale = max(max(spanX, spanY), 1e-9)
    val paths = regions.map { region ->
        Path().apply {
            for (ring in region.rings) {
                var i = 0
                while (i < ring.size) {
                    val x = ((ring[i] - minLon) * cosLat / scale).toFloat()
                    val y = ((maxLat - ring[i + 1]) / scale).toFloat()
                    if (i == 0) moveTo(x, y) else lineTo(x, y)
                    i += 2
                }
                close()
            }
        }
    }
    return MapPaths(paths, (spanX / scale).toFloat(), (spanY / scale).toFloat(), regions.size)
}

private sealed interface MapState {
    data object Loading : MapState
    data object Failed : MapState
    class Ready(val map: MapPaths) : MapState
}

/**
 * Peta batas wilayah kabupaten dan kota (F49). Nilai per wilayah (BPS) belum dimuat, sehingga
 * peta hanya menampilkan batas. Atribusi geoBoundaries wajib tampil.
 */
@Composable
fun MapContent() {
    val context = LocalContext.current
    var state by remember { mutableStateOf<MapState>(MapState.Loading) }
    LaunchedEffect(Unit) {
        state = withContext(Dispatchers.IO) {
            runCatching { buildMapPaths(parseRegions(readAsset(context))) }
                .fold({ MapState.Ready(it) }, { MapState.Failed })
        }
    }

    Column(modifier = Modifier.fillMaxWidth().padding(16.dp)) {
        when (val s = state) {
            MapState.Loading -> Text(stringResource(R.string.plat_map_loading))
            MapState.Failed -> Text(stringResource(R.string.plat_map_failed))
            is MapState.Ready -> MapBody(s.map)
        }
    }
}

@Composable
private fun MapBody(map: MapPaths) {
    val fill = MaterialTheme.colorScheme.primaryContainer
    val line = MaterialTheme.colorScheme.primary
    Text(stringResource(R.string.plat_map_count, map.count), style = MaterialTheme.typography.bodyMedium)
    Text(stringResource(R.string.plat_map_no_values), style = MaterialTheme.typography.bodySmall)
    Canvas(modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
        val factor = min(size.width / map.width, size.height / map.height)
        val offsetX = (size.width - map.width * factor) / 2f
        val offsetY = (size.height - map.height * factor) / 2f
        withTransform({
            translate(offsetX, offsetY)
            scale(factor, factor, pivot = Offset.Zero)
        }) {
            map.paths.forEach { path ->
                drawPath(path, color = fill)
                drawPath(path, color = line, style = Stroke(width = 1f / factor))
            }
        }
    }
    Text(stringResource(R.string.plat_map_attribution), style = MaterialTheme.typography.labelSmall)
}

private fun readAsset(context: Context): String =
    context.assets.open(GEO_ASSET).bufferedReader().use { it.readText() }
