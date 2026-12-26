package tv.mediacabinet.core.api

import kotlinx.coroutines.runBlocking
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.assertEquals
import org.junit.Test

/** The address that's kept when connecting to a server. */
class ConnectTest {
    private val info = MockResponse().setBody(
        """{"name":"Cabinet","version":"2026.3.0","min_app_version":"0.0.0",
           "min_app_versions":{"android":"0.0.0","apple":"0.0.0","tizen":"0.0.0","webos":"0.0.0"}}""",
    )

    @Test
    fun `a server that answers where it was asked keeps its address`() = runBlocking {
        MockWebServer().use { server ->
            server.enqueue(info)
            val address = server.url("/")
            val (found, home) = Api(address, OkHttpClient()).connect()
            assertEquals("Cabinet", found.name)
            assertEquals(address, home)
        }
    }

    @Test
    fun `a redirect, such as to HTTPS, is followed for good`() = runBlocking {
        MockWebServer().use { proxy ->
            MockWebServer().use { server ->
                server.enqueue(info)
                proxy.enqueue(
                    MockResponse().setResponseCode(301).setHeader("Location", server.url("/api/server-info")),
                )
                val (_, home) = Api(proxy.url("/"), OkHttpClient()).connect()
                assertEquals(server.url("/"), home)
            }
        }
    }

    @Test
    fun `an answer from somewhere else doesn't change the address`() = runBlocking {
        MockWebServer().use { server ->
            server.enqueue(MockResponse().setResponseCode(302).setHeader("Location", server.url("/elsewhere?a=1")))
            server.enqueue(info)
            val address = server.url("/")
            assertEquals(address, Api(address, OkHttpClient()).connect().second)
        }
    }
}
