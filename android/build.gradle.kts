// standalone build for :feature:comic, merge into the app's (the app's root file also applies ksp etc.).
plugins {
    alias(libs.plugins.android.library) apply false
    alias(libs.plugins.kotlin.compose) apply false
}
