package com.opis365.viewer

import android.app.Application
import android.content.Context
import android.content.pm.ApplicationInfo
import com.opis365.viewer.data.DocumentRepository
import com.opis365.viewer.data.RustDocumentEngine
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch

class OpisApplication : Application() {
    lateinit var repository: DocumentRepository
        private set
    lateinit var engine: RustDocumentEngine
        private set

    private val appScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    override fun onCreate() {
        super.onCreate()
        repository = DocumentRepository(this)
        engine = RustDocumentEngine(this)

        if ((applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0) {
            appScope.launch {
                runCatching {
                    val seeder = Class.forName("com.opis365.viewer.data.DebugSampleSeeder")
                    val method = seeder.getMethod(
                        "seedIfNeededBlocking",
                        Context::class.java,
                        DocumentRepository::class.java,
                    )
                    method.invoke(null, this@OpisApplication, repository)
                }
            }
        }
    }
}
