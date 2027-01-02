package tv.mediacabinet.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import tv.mediacabinet.core.api.MinAppVersions
import tv.mediacabinet.core.api.ServerInfo

class VersionTest {
    private fun server(version: String, minApp: String = "0.0.0") = ServerInfo(
        minAppVersion = "0.0.0",
        minAppVersions = MinAppVersions(android = minApp, apple = "0.0.0", tizen = "0.0.0", webos = "0.0.0"),
        name = "Cabinet",
        version = version,
    )

    @Test
    fun versionsCompareByNumber() {
        assertTrue(meetsMinimum("2027.10.0", "2027.9.1"))
        assertFalse(meetsMinimum("2026.9.9", "2027.1.0"))
        // A dev build counts as the version it's working toward.
        assertTrue(meetsMinimum("2027.1.0-dev", "2027.1.0"))
    }

    @Test
    fun theOneThatIsTooOldIsTheOneToUpdate() {
        assertNull(versionProblem(server(MIN_SERVER_VERSION), "2027.1.0"))
        assertEquals(
            "Cabinet runs Media Cabinet 2026.3.2, and this app needs $MIN_SERVER_VERSION or later. Update the server to connect.",
            versionProblem(server("2026.3.2"), "2027.1.0"),
        )
        assertEquals(
            "Cabinet needs version 2027.2.0 of this app or later. Update the app to connect.",
            versionProblem(server("2027.2.0", minApp = "2027.2.0"), "2027.1.0"),
        )
    }
}
