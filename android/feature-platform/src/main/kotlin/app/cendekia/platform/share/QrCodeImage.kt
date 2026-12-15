package app.cendekia.platform.share

import android.graphics.Bitmap
import android.graphics.Color
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel

/** Gambar QR satu bingkai `CDQ|...` (F54). Dibuat dengan ZXing; pemindaian dilakukan di perangkat lain. */
@Composable
fun QrCodeImage(
    text: String,
    contentDescription: String,
    size: Dp = 300.dp,
    modifier: Modifier = Modifier,
) {
    val bitmap = remember(text) { renderQr(text, PIXELS) }
    Image(
        bitmap = bitmap.asImageBitmap(),
        contentDescription = contentDescription,
        modifier = modifier.size(size),
    )
}

private const val PIXELS = 768

internal fun renderQr(text: String, pixels: Int): Bitmap {
    val hints: Map<EncodeHintType, Any> = mapOf(
        EncodeHintType.ERROR_CORRECTION to ErrorCorrectionLevel.L,
        EncodeHintType.MARGIN to 2,
    )
    val matrix = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, pixels, pixels, hints)
    val colors = IntArray(pixels * pixels) { i ->
        if (matrix.get(i % pixels, i / pixels)) Color.BLACK else Color.WHITE
    }
    val bitmap = Bitmap.createBitmap(pixels, pixels, Bitmap.Config.ARGB_8888)
    bitmap.setPixels(colors, 0, pixels, 0, 0, pixels, pixels)
    return bitmap
}
