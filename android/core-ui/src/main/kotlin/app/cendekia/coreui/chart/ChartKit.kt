package app.cendekia.coreui.chart

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

/** Pasangan label dan nilai. Nilai non-finit dilewati. */
data class ChartPoint(val label: String, val value: Double)

private fun List<ChartPoint>.finite(): List<ChartPoint> = filter { it.value.isFinite() }

@Composable
fun LineChart(points: List<ChartPoint>, description: String, modifier: Modifier = Modifier) {
    val data = points.finite()
    val line = MaterialTheme.colorScheme.primary
    val axis = MaterialTheme.colorScheme.outlineVariant
    Canvas(
        modifier
            .fillMaxWidth()
            .height(180.dp)
            .semantics { contentDescription = description },
    ) {
        if (data.size < 2) return@Canvas
        val min = data.minOf { it.value }
        val span = (data.maxOf { it.value } - min).takeIf { it > 0.0 } ?: 1.0
        val step = size.width / (data.size - 1)
        val path = Path()
        data.forEachIndexed { i, point ->
            val x = i * step
            val y = size.height - ((point.value - min) / span * size.height).toFloat()
            if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
        }
        drawLine(axis, Offset(0f, size.height), Offset(size.width, size.height), strokeWidth = 2f)
        drawPath(path, line, style = Stroke(width = 4f))
    }
}

@Composable
fun BarChart(points: List<ChartPoint>, description: String, modifier: Modifier = Modifier) {
    val data = points.finite()
    val bar = MaterialTheme.colorScheme.primary
    val axis = MaterialTheme.colorScheme.outlineVariant
    Canvas(
        modifier
            .fillMaxWidth()
            .height(180.dp)
            .semantics { contentDescription = description },
    ) {
        if (data.isEmpty()) return@Canvas
        val max = data.maxOf { it.value }.takeIf { it > 0.0 } ?: 1.0
        val slot = size.width / data.size
        val barWidth = slot * 0.6f
        data.forEachIndexed { i, point ->
            val h = (point.value / max * size.height).toFloat().coerceAtLeast(0f)
            drawRect(
                bar,
                topLeft = Offset(i * slot + (slot - barWidth) / 2f, size.height - h),
                size = Size(barWidth, h),
            )
        }
        drawLine(axis, Offset(0f, size.height), Offset(size.width, size.height), strokeWidth = 2f)
    }
}
