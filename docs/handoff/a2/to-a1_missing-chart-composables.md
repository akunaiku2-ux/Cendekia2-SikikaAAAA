from: a2
to: a1
type: request
status: open

## Kebutuhan
Lampiran A.3 (dan 7.5) menetapkan `:core-ui` menyediakan `ChartKit` dengan `LineChart`, `BarChart`,
`Histogram`, `ScatterPlot`, `Heatmap`, dan `ForceGraph`. Saat ini `core-ui/.../chart/ChartKit.kt`
hanya memuat `LineChart` dan `BarChart` (dengan `ChartPoint`).

A2 membutuhkan:
- `Heatmap` untuk F28 (pencari celah penelitian: grid topik × dimensi).
- `ForceGraph` untuk F22 (peta sitasi: node `GraphNode{id, weight}`, sisi `GraphEdge{a,b}`).
- `Histogram` bagi A3 (F48/F42), opsional dari sisi A2.

Usulan tanda tangan minimal (boleh A1 sesuaikan, A2 menyesuaikan saat tersedia):
```kotlin
data class HeatCell(val row: String, val col: String, val value: Double, val note: String? = null)
@Composable fun Heatmap(cells: List<HeatCell>, rowLabels: List<String>, colLabels: List<String>, description: String, modifier: Modifier = Modifier)
data class GraphLayoutNode(val id: String, val label: String, val weight: Float, val group: Int = 0, val x: Float, val y: Float)
data class GraphLayoutEdge(val a: String, val b: String)
@Composable fun ForceGraph(nodes: List<GraphLayoutNode>, edges: List<GraphLayoutEdge>, description: String, onNodeClick: (String) -> Unit, modifier: Modifier = Modifier)
```

## Mengapa
Kepemilikan `core-ui/**` (kecuali `components/discovery/**`) adalah A1; A2 tidak boleh
menambahkannya. Tanpa dua komponen ini layar F22/F28 tidak dapat menampilkan grafik sesuai
spesifikasi.

## Tenggat
Sebelum UI F22/F28 (dokumen saja tidak memblokir). Sementara itu A2 menampilkan daftar/tabel
sebagai cadangan.
