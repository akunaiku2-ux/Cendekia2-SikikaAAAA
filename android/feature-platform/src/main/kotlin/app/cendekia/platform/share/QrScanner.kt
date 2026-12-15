package app.cendekia.platform.share

import android.content.Context
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/** Hasil dorongan satu bingkai ke perakit (F54). */
sealed interface ScanProgress {
    data class Partial(val received: Int, val total: Int) : ScanProgress
    class Complete(val bytes: ByteArray) : ScanProgress
}

/** Sesi pindai: satu paket `.cendekia` dirakit dari bingkai yang datang tidak berurutan. */
interface QrSession {
    /** Melempar bila bingkai bukan milik cendekia atau tidak cocok dengan paket. */
    fun push(frame: String): ScanProgress
}

/** Mendekode teks QR dari bidang Y sebuah frame kamera. Rotasi tidak diperlukan karena pola QR invarian rotasi. */
internal fun decodeQrText(image: ImageProxy): String? {
    val plane = image.planes[0]
    val buffer = plane.buffer
    val width = image.width
    val height = image.height
    val stride = plane.rowStride
    val luma = ByteArray(width * height)
    for (y in 0 until height) {
        val start = y * stride
        if (start + width > buffer.limit()) break
        buffer.position(start)
        buffer.get(luma, y * width, width)
    }
    val source = PlanarYUVLuminanceSource(luma, width, height, 0, 0, width, height, false)
    val hints = mapOf(
        DecodeHintType.TRY_HARDER to true,
        DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
    )
    return try {
        QRCodeReader().decode(BinaryBitmap(HybridBinarizer(source)), hints).text
    } catch (_: ReaderException) {
        null
    }
}

private class CameraHandle(val executor: ExecutorService) {
    var provider: ProcessCameraProvider? = null
}

/** Pratinjau kamera belakang dengan pemindai QR (CameraX + ZXing, tanpa layanan Google). */
@Composable
fun QrScanner(onText: (String) -> Unit, modifier: Modifier = Modifier) {
    val context: Context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val currentOnText by rememberUpdatedState(onText)
    val handle = remember { CameraHandle(Executors.newSingleThreadExecutor()) }

    DisposableEffect(Unit) {
        onDispose {
            handle.provider?.unbindAll()
            handle.executor.shutdown()
        }
    }

    AndroidView(
        modifier = modifier,
        factory = { ctx ->
            val previewView = PreviewView(ctx)
            val mainExecutor = ContextCompat.getMainExecutor(ctx)
            val future = ProcessCameraProvider.getInstance(ctx)
            future.addListener({
                val provider = future.get()
                handle.provider = provider
                val preview = Preview.Builder().build().also {
                    it.surfaceProvider = previewView.surfaceProvider
                }
                val analysis = ImageAnalysis.Builder()
                    .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                    .build()
                analysis.setAnalyzer(handle.executor) { image: ImageProxy ->
                    try {
                        decodeQrText(image)?.let { text -> mainExecutor.execute { currentOnText(text) } }
                    } finally {
                        image.close()
                    }
                }
                provider.unbindAll()
                provider.bindToLifecycle(lifecycleOwner, CameraSelector.DEFAULT_BACK_CAMERA, preview, analysis)
            }, mainExecutor)
            previewView
        },
    )
}
