package com.winland.server.engine.usecase

import android.content.Context
import com.winland.server.StorageAccessPolicy
import com.winland.server.engine.ChrootInstaller

class PrepareRunUseCase {
    data class Result(
        val canLaunch: Boolean,
        val message: String
    )

    suspend operator fun invoke(context: Context, distroId: String = "debian"): Result {
        // Authoritative launch gate (mirrors the dashboard button state, so no
        // caller path can start the guest with redacted storage): without a
        // raw filesystem grant the guest bind shows empty folders.
        if (!StorageAccessPolicy.current(context).canStartSession) {
            return Result(
                canLaunch = false,
                message = "Storage access required: grant file access first"
            )
        }
        val currentStatus = ChrootInstaller.getChrootStatus(context, distroId)
        return if (currentStatus.ready) {
            Result(
                canLaunch = true,
                message = "Run started"
            )
        } else {
            Result(
                canLaunch = false,
                message = currentStatus.reason
            )
        }
    }
}
