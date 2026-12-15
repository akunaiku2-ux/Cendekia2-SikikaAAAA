package app.cendekia.platform.map

import android.content.Context
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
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

/** geo_id → nilai penduduk, hanya wilayah yang kodenya sudah dipastikan (`tools/geo/build_nilai_peta.py`). */
const val VALUE_ASSET = "geo/nilai_peta_penduduk.csv"

/** Palet ColorBrewer Blues 5 kelas, sama dengan `PALETTE` di `cendekia-platform/src/choropleth.rs`. */
private val PALETTE_HEX = listOf("#eff3ff", "#bdd7e7", "#6baed6", "#3182bd", "#08519c")
private const val CLASSES = 5

/** Satu wilayah: id geoBoundaries, nama, dan cincin koordinat `lon, lat, lon, lat, …` dalam derajat. */
class RegionShape(val id: String, val name: String, val rings: List<DoubleArray>)

/**
 * Jalur wilayah yang sudah diproyeksikan ke kotak `width × height` (sisi terpanjang = 1).
 * `ids[i]` adalah id geoBoundaries untuk `paths[i]`.
 */
class MapPaths(
    val paths: List<Path>,
    val ids: List<String>,
    val width: Float,
    val height: Float,
    val count: Int,
)

/** Membaca FeatureCollection geoBoundaries. Hanya `Polygon` dan `MultiPolygon` yang dipakai. */
fun parseRegions(json: String): List<RegionShape> {
    val features = JSONObject(json).getJSONArray("features")
    val out = ArrayList<RegionShape>(features.length())
    for (i in 0 until features.length()) {
        val feature = features.getJSONObject(i)
        val properties = feature.getJSONObject("properties")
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
        out.add(RegionShape(properties.optString("shapeID"), properties.optString("shapeName"), rings))
    }
    return out
}

/** Membaca `geo_id,nilai` (baris pertama header). Baris yang rusak dilewati. */
fun parseValues(csv: String): Map<String, Double> {
    val out = HashMap<String, Double>()
    csv.lineSequence().drop(1).forEach { line ->
        val cols = line.trim().split(',')
        if (cols.size >= 2) {
            cols[1].toDoubleOrNull()?.let { out[cols[0]] = it }
        }
    }
    return out
}

/**
 * Batas kelas kuantil. Sama dengan `breaks` (Scheme::Quantile) di Rust: `classes - 1` batas
 * yang diambil dari posisi kuantil nilai yang sudah diurutkan.
 */
fun quantileBreaks(values: Collection<Double>, classes: Int): List<Double> {
    if (values.isEmpty() || classes < 2) return emptyList()
    val sorted = values.sorted()
    val n = sorted.size
    return (1 until classes).map { sorted[min(n - 1, it * n / classes)] }
}

/** Indeks kelas (0 until jumlah batas + 1) untuk `value`. */
fun classOf(value: Double, breaks: List<Double>): Int = breaks.count { value > it }

/**
 * Proyeksi ekuirektangular dengan koreksi kosinus lintang tengah. Hasilnya dinormalisasi
 * sehingga sisi terpanjang bernilai 1, dan sumbu y menurun ke bawah seperti layar.
 */
fun buildMapPaths(regions: List<RegionShape>): MapPaths {
    if (regions.isEmpty()) return MapPaths(emptyList(), emptyList(), 1f, 1f, 0)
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
    return MapPaths(
        paths = paths,
        ids = regions.map { it.id },
        width = (spanX / scale).toFloat(),
        height = (spanY / scale).toFloat(),
        count = regions.size,
    )
}

private sealed interface MapState {
    data object Loading : MapState
    data object Failed : MapState
    class Ready(val map: MapPaths, val values: Map<String, Double>) : MapState
}

/**
 * Peta kabupaten dan kota (F49). Wilayah dengan nilai diwarnai per kelas kuantil; wilayah tanpa
 * nilai (belum dipastikan kodenya) abu-abu. Atribusi geoBoundaries dan sumber penduduk wajib tampil.
 */
@Composable
fun MapContent() {
    val context = LocalContext.current
    var state by remember { mutableStateOf<MapState>(MapState.Loading) }
    LaunchedEffect(Unit) {
        state = withContext(Dispatchers.IO) {
            runCatching {
                // Nilai yang gagal dimuat tidak menghentikan batas wilayah; peta tampil abu-abu.
                val values = runCatching { parseValues(readAsset(context, VALUE_ASSET)) }
                    .getOrDefault(emptyMap())
                MapState.Ready(buildMapPaths(parseRegions(readAsset(context, GEO_ASSET))), values)
            }.getOrElse { MapState.Failed }
        }
    }

    Column(modifier = Modifier.fillMaxWidth().padding(16.dp)) {
        when (val s = state) {
            MapState.Loading -> Text(stringResource(R.string.plat_map_loading))
            MapState.Failed -> Text(stringResource(R.string.plat_map_failed))
            is MapState.Ready -> MapBody(s.map, s.values)
        }
    }
}

@Composable
private fun MapBody(map: MapPaths, values: Map<String, Double>) {
    val palette = PALETTE_HEX.map { Color(android.graphics.Color.parseColor(it)) }
    val grey = MaterialTheme.colorScheme.surfaceVariant
    val line = MaterialTheme.colorScheme.outline
    val breaks = remember(values) { quantileBreaks(values.values, CLASSES) }
    val pending = map.ids.count { it !in values }

    Text(stringResource(R.string.plat_map_count, map.count), style = MaterialTheme.typography.bodyMedium)
    Text(stringResource(R.string.plat_map_pending, pending), style = MaterialTheme.typography.bodySmall)
    Canvas(modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
        val factor = min(size.width / map.width, size.height / map.height)
        val offsetX = (size.width - map.width * factor) / 2f
        val offsetY = (size.height - map.height * factor) / 2f
        withTransform({
            translate(offsetX, offsetY)
            scale(factor, factor, pivot = Offset.Zero)
        }) {
            map.paths.forEachIndexed { i, path ->
                val value = values[map.ids[i]]
                val fill = if (value == null) grey else palette[classOf(value, breaks)]
                drawPath(path, color = fill)
                drawPath(path, color = line, style = Stroke(width = 1f / factor))
            }
        }
    }
    if (breaks.isNotEmpty()) Legend(breaks, values, palette)
    Text(stringResource(R.string.plat_map_legend), style = MaterialTheme.typography.labelMedium)
    Text(stringResource(R.string.plat_map_values_source), style = MaterialTheme.typography.labelSmall)
    Text(stringResource(R.string.plat_map_attribution), style = MaterialTheme.typography.labelSmall)
}

@Composable
private fun Legend(breaks: List<Double>, values: Map<String, Double>, palette: List<Color>) {
    val edges = listOf(values.values.min()) + breaks + listOf(values.values.max())
    Column(modifier = Modifier.padding(vertical = 4.dp)) {
        edges.zipWithNext().forEachIndexed { i, (lo, hi) ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(modifier = Modifier.size(14.dp).background(palette[min(i, palette.size - 1)]))
                Spacer(modifier = Modifier.width(8.dp))
                Text("%,.0f – %,.0f".format(lo, hi), style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}

private fun readAsset(context: Context, name: String): String =
    context.assets.open(name).bufferedReader().use { it.readText() }
