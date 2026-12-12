package com.opis365.viewer

import android.app.Application
import android.content.pm.ApplicationInfo
import com.opis365.viewer.data.DebugSampleSeeder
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

        appScope.launch {
            engine.pruneCaches()
            if ((applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0) {
                DebugSampleSeeder.seedIfNeededBlocking(this@OpisApplication, repository)
            }
        }
    }
}
