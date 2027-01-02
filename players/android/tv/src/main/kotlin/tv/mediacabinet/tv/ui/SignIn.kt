package tv.mediacabinet.tv.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import tv.mediacabinet.core.api.Api
import tv.mediacabinet.core.api.PairingStarted
import tv.mediacabinet.core.api.PairingState
import tv.mediacabinet.core.versionProblem
import tv.mediacabinet.tv.AppModel
import tv.mediacabinet.tv.BuildConfig
import tv.mediacabinet.tv.Screen

/**
 * A text field for a remote: a ring when focused, and OK opens the keyboard.
 * Kept in the top half of the screen by its screen, clear of the keyboard.
 */
@Composable
fun TvTextField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    focusKey: String,
    modifier: Modifier = Modifier,
    first: Boolean = false,
    keyboardType: KeyboardType = KeyboardType.Text,
    imeAction: ImeAction = ImeAction.Done,
    onAction: () -> Unit = {},
) {
    var focused by remember { mutableStateOf(false) }
    BasicTextField(
        value = value,
        onValueChange = onValueChange,
        singleLine = true,
        textStyle = MaterialTheme.typography.bodyLarge.copy(color = Palette.text),
        cursorBrush = SolidColor(Palette.accent),
        keyboardOptions = KeyboardOptions(keyboardType = keyboardType, imeAction = imeAction, autoCorrectEnabled = false),
        keyboardActions = KeyboardActions(onAny = { onAction() }),
        modifier = modifier
            .focusKey(focusKey, first)
            .onFocusChanged { focused = it.isFocused },
        decorationBox = { field ->
            Box(
                Modifier
                    .background(Palette.surface, RoundedCornerShape(Tv.controlRadius))
                    .border(
                        Tv.focusRing,
                        when {
                            focused -> Palette.accent
                            else -> Palette.borderControl
                        },
                        RoundedCornerShape(Tv.controlRadius),
                    )
                    .padding(horizontal = tv(24), vertical = tv(16)),
            ) {
                if (value.isEmpty()) {
                    Text(placeholder, style = MaterialTheme.typography.bodyLarge, color = Palette.textMuted)
                }
                field()
            }
        },
    )
}

/** Asks where the server is. */
@Composable
fun ConnectScreen(model: AppModel) {
    var address by remember { mutableStateOf(model.account.server?.toString()?.trimEnd('/') ?: "") }
    var problem by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    fun connect() {
        val server = Api.normaliseAddress(address)
        if (server == null) {
            problem = "That isn't a server address."
            return
        }
        busy = true
        problem = null
        scope.launch {
            try {
                val (info, answeredAt) = Api(server, model.http).connect()
                val outdated = versionProblem(info, BuildConfig.VERSION_NAME)
                if (outdated != null) {
                    problem = outdated
                } else {
                    model.account.server = answeredAt
                    model.show(Screen.Pair)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                problem = "Can't reach a Media Cabinet server at $server."
            } finally {
                busy = false
            }
        }
    }

    // Everything in the top half, clear of the on-screen keyboard.
    Column(
        Modifier.fillMaxSize().padding(top = Tv.safeTopBottom * 2),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text("Connect to your server", style = MaterialTheme.typography.headlineMedium)
        Spacer(Modifier.height(tv(16)))
        Text(
            "The address you open Media Cabinet at, such as 192.168.1.20:8420.",
            color = Palette.textSecondary,
        )
        Spacer(Modifier.height(tv(32)))
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(tv(24))) {
            TvTextField(
                value = address,
                onValueChange = { address = it },
                placeholder = "Server address",
                focusKey = "address",
                first = true,
                keyboardType = KeyboardType.Uri,
                imeAction = ImeAction.Go,
                onAction = ::connect,
                modifier = Modifier.width(tv(800)),
            )
            TvButton(
                label = when {
                    busy -> "Connecting…"
                    else -> "Connect"
                },
                onClick = {
                    if (!busy && address.isNotBlank()) {
                        connect()
                    }
                },
                focusKey = "connect",
                primary = true,
            )
        }
        problem?.let {
            Spacer(Modifier.height(tv(24)))
            Text(it, color = Palette.missing, textAlign = TextAlign.Center)
        }
    }
}

/** Shows a code to approve on the web, and waits for it. */
@Composable
fun PairScreen(model: AppModel) {
    val server = model.account.server ?: return
    val api = remember(server) { model.api() }
    var attempt by remember { mutableIntStateOf(0) }
    var pairing by remember { mutableStateOf<PairingStarted?>(null) }
    var problem by remember { mutableStateOf<String?>(null) }
    var guests by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    LaunchedEffect(server) {
        guests = runCatching { api.serverInfo().guestAccess }.getOrDefault(false)
    }
    LaunchedEffect(attempt) {
        pairing = null
        problem = null
        val started = try {
            api.startPairing(model.account.deviceName)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            problem = e.explain()
            return@LaunchedEffect
        }
        pairing = started
        while (true) {
            delay(started.pollEverySeconds.coerceAtLeast(1) * 1000)
            // The network comes and goes; the next poll tries again.
            val status = try {
                api.pollPairing(started.secret)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                continue
            }
            val session = status.session
            when (status.state) {
                PairingState.Approved -> if (session != null) {
                    model.signedIn(session.token)
                    return@LaunchedEffect
                }
                PairingState.Declined -> {
                    pairing = null
                    problem = "That was turned away."
                    return@LaunchedEffect
                }
                // Took too long: a fresh code, without anyone having to ask.
                PairingState.Expired -> {
                    attempt++
                    return@LaunchedEffect
                }
                else -> Unit
            }
        }
    }

    // The pairing page, without the code: it's typed in there, as the screen says.
    val address = server.resolve(pairing?.path?.substringBefore('?') ?: "/pair").toString()
    Column(
        Modifier.fillMaxSize().padding(vertical = Tv.safeTopBottom),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text("Sign in", style = MaterialTheme.typography.headlineMedium)
        Spacer(Modifier.height(tv(24)))
        Text("On your phone or computer, go to", color = Palette.textSecondary)
        Spacer(Modifier.height(tv(16)))
        Text(address.removePrefix("http://").removePrefix("https://"), style = MaterialTheme.typography.titleLarge)
        Spacer(Modifier.height(tv(16)))
        Text("and enter this code:", color = Palette.textSecondary)
        Text(
            pairing?.code ?: "…",
            style = MaterialTheme.typography.displaySmall,
            color = Palette.accentHover,
            fontWeight = FontWeight.ExtraBold,
            letterSpacing = 4.sp,
            modifier = Modifier.padding(top = tv(16), bottom = tv(32)),
        )
        problem?.let {
            Text(it, color = Palette.missing, textAlign = TextAlign.Center)
            Spacer(Modifier.height(tv(24)))
        }
        Row(horizontalArrangement = Arrangement.spacedBy(tv(24))) {
            if (problem != null) {
                TvButton("Try again", onClick = { attempt++ }, focusKey = "retry")
            }
            if (guests) {
                TvButton(
                    "Continue as guest",
                    onClick = {
                        problem = null
                        scope.launch {
                            try {
                                model.signedIn(api.guest(model.account.deviceName).token)
                            } catch (e: CancellationException) {
                                throw e
                            } catch (e: Exception) {
                                problem = e.explain()
                            }
                        }
                    },
                    focusKey = "guest",
                )
            }
            TvButton("Change server", onClick = model::changeServer, focusKey = "change", first = true)
        }
    }
}

/** Shown instead of the app when it and the server are too far apart to work together. */
@Composable
fun OutdatedScreen(model: AppModel, problem: String) {
    Column(
        Modifier.fillMaxSize().padding(vertical = Tv.safeTopBottom),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text("Time to update", style = MaterialTheme.typography.headlineMedium)
        Spacer(Modifier.height(tv(24)))
        Text(problem, color = Palette.textSecondary, textAlign = TextAlign.Center, modifier = Modifier.width(tv(1000)))
        Spacer(Modifier.height(tv(32)))
        Row(horizontalArrangement = Arrangement.spacedBy(tv(24))) {
            TvButton(
                label = when {
                    model.checkingVersions -> "Checking…"
                    else -> "Try again"
                },
                onClick = model::checkVersions,
                focusKey = "retry",
                first = true,
            )
            TvButton("Change server", onClick = model::changeServer, focusKey = "change")
        }
    }
}
