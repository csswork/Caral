package app.caral.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.caral.AppModel
import app.caral.Tab
import app.caral.ui.Card
import app.caral.ui.FontSize
import app.caral.ui.IconBadge
import app.caral.ui.IconName
import app.caral.ui.L
import app.caral.ui.LinkButton
import app.caral.ui.LogoMark
import app.caral.ui.Space
import app.caral.ui.Theme

/** 首次使用：粘贴订阅链接，或与 Mac 配对同步。对应 macOS 版 WelcomeView。 */
@Composable
fun WelcomeScreen() {
    val c = Theme.colors
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = Space.xxl, vertical = Space.xxxl),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        LogoMark(72.dp)
        Spacer(Modifier.height(Space.xl))
        Text(L("welcome.title"), fontSize = FontSize.title, fontWeight = FontWeight.Bold, color = c.text)
        Spacer(Modifier.height(Space.s))
        Text(L("welcome.subtitle"), fontSize = FontSize.footnote, color = c.text2)
        Spacer(Modifier.height(Space.xxl))
        AddSubscriptionRow { AppModel.tab = Tab.HOME }
        Spacer(Modifier.height(Space.xxl))
        Card {
            Column(verticalArrangement = Arrangement.spacedBy(Space.l)) {
                Point(IconName.LOCK, L("welcome.p1_title"), L("welcome.p1_detail"))
                Point(IconName.SHIELD_CHECK, L("welcome.p2_title"), L("welcome.p2_detail"))
                Point(IconName.SYNC, L("welcome.p3_title"), L("welcome.p3_detail"))
            }
        }
        Spacer(Modifier.height(Space.l))
        Text(L("welcome.lan_hint"), fontSize = FontSize.caption, color = c.text3)
        LinkButton(L("lan.section") + " →") { AppModel.tab = Tab.SETTINGS }
    }
}

@Composable
private fun Point(icon: IconName, title: String, detail: String) {
    val c = Theme.colors
    Row(verticalAlignment = Alignment.CenterVertically) {
        IconBadge(icon, c.accentText, c.accentSoft)
        Spacer(Modifier.width(Space.l))
        Column {
            Text(title, fontSize = FontSize.body, fontWeight = FontWeight.SemiBold, color = c.text)
            Text(detail, fontSize = FontSize.footnote, color = c.text2)
        }
    }
}
