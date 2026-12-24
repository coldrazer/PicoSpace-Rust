plugins {
    id("com.android.application") version "8.13.2"
}

android {
    namespace = "com.picospatialbench.nativebench"
    compileSdk = 36
    buildToolsVersion = "36.0.0"
    defaultConfig {
        applicationId = "com.picospatialbench.nativebench"
        minSdk = 29
        targetSdk = 35
        versionCode = 4
        versionName = "1.2.0"
        ndk { abiFilters.add("arm64-v8a") }
    }
    sourceSets.getByName("main").jniLibs.srcDir(layout.buildDirectory.dir("rustJni"))
}

dependencies {
    implementation("org.khronos.openxr:openxr_loader_for_android:1.1.65")
}

val nativeBuild by tasks.registering(Exec::class) {
    workingDir(rootDir)
    commandLine("sh", "build-native.sh")
}
tasks.named("preBuild") { dependsOn(nativeBuild) }
