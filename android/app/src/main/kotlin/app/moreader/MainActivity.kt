package app.moreader

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import app.moreader.ui.AppRoot
import app.moreader.ui.theme.MoreaderTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        val container = (application as MoreaderApplication).container
        setContent {
            MoreaderTheme {
                AppRoot(container)
            }
        }
    }
}
