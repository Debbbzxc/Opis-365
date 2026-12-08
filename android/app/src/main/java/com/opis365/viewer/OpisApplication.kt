package com.opis365.viewer

import android.app.Application
import com.opis365.viewer.data.DocumentRepository
import com.opis365.viewer.data.RustDocumentEngine

class OpisApplication : Application() {
    lateinit var repository: DocumentRepository
        private set
    lateinit var engine: RustDocumentEngine
        private set

    override fun onCreate() {
        super.onCreate()
        repository = DocumentRepository(this)
        engine = RustDocumentEngine(this)
    }
}
