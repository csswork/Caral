import Charts
import SwiftUI

struct HomeView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        NavigationStack {
            ScrollView {
                if model.loaded {
                    VStack(spacing: Space.l) {
                        if model.profiles.isEmpty { Welcome() } else { dashboard }
                    }
                    .padding(.horizontal, Space.xl).padding(.bottom, Space.xxl)
                }
            }
            .background(Theme.bg)
            .navigationTitle("Caral").navigationBarTitleDisplayMode(.inline)
        }
    }

    @ViewBuilder private var dashboard: some View {
        DemoNotice()
        ConnectPanel()
        NodeCard()
        TrafficCard()
        SiteTestCard()
        IpCard()
    }
}

/// 说明哪些是模拟的，避免误以为手机已经走代理。
private struct DemoNotice: View {
    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Space.m) {
            Image(systemName: "testtube.2").foregroundStyle(Theme.amber)
            VStack(alignment: .leading, spacing: 2) {
                Text(L("ios.demo_title")).font(.footnote.weight(.semibold)).foregroundStyle(Theme.text)
                Text(L("ios.demo_hint")).font(.caption).foregroundStyle(Theme.text2)
            }
            Spacer(minLength: 0)
        }
        .padding(Space.l)
        .background(Theme.amberFill.opacity(0.12), in: RoundedRectangle(cornerRadius: Radius.control + 2, style: .continuous))
    }
}

private struct ConnectPanel: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(spacing: Space.xl) {
            PowerButton()
            VStack(spacing: Space.xs) {
                Text(title).font(.title2.weight(.semibold)).foregroundStyle(Theme.text)
                Text(model.connected ? Fmt.clock(model.uptime) : L("home.subtitle_idle"))
                    .font(model.connected ? .body.monospacedDigit() : .footnote)
                    .foregroundStyle(Theme.text2).multilineTextAlignment(.center)
            }
            VStack(spacing: Space.m) {
                Picker(L("home.mode"), selection: Binding(get: { model.mode }, set: { model.setMode($0) })) {
                    Text(L("mode.rule")).tag(ProxyMode.rule)
                    Text(L("mode.global_short")).tag(ProxyMode.global)
                    Text(L("mode.direct")).tag(ProxyMode.direct)
                }
                .pickerStyle(.segmented)
                Text(hint).font(.caption).foregroundStyle(Theme.text3)
            }
        }
        .frame(maxWidth: .infinity).padding(.vertical, Space.l)
    }

    private var title: String {
        if model.connecting { return model.connected ? L("home.disconnecting") : L("home.connecting") }
        return model.connected ? L("home.connected") : L("home.disconnected")
    }

    private var hint: String {
        switch model.mode {
        case .rule: L("mode.rule_hint")
        case .global: L("mode.global_hint")
        case .direct: L("mode.direct_hint")
        }
    }
}

private struct PowerButton: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let on = model.connected
        Button { model.toggleConnection() } label: {
            ZStack {
                Circle().strokeBorder(on ? Theme.accentLine : Theme.stroke, lineWidth: 1)
                Circle()
                    .fill(on
                        ? AnyShapeStyle(LinearGradient(colors: [Theme.accentTop, Theme.accent], startPoint: .top, endPoint: .bottom))
                        : AnyShapeStyle(Theme.surface))
                    .overlay(Circle().strokeBorder(on ? .clear : Theme.strokeStrong))
                    .padding(Space.l)
                if model.connecting {
                    ProgressView().controlSize(.large).tint(on ? Theme.onAccent : Theme.text2)
                } else {
                    Image(systemName: "power").font(.system(size: 46, weight: .medium)).foregroundStyle(on ? Theme.onAccent : Theme.text2)
                }
            }
            .frame(width: 164, height: 164).contentShape(Circle())
        }
        .buttonStyle(.plain)
        .disabled(model.connecting)
        .animation(.easeOut(duration: 0.3), value: on)
        .sensoryFeedback(.impact, trigger: on)
        .accessibilityLabel(on ? L("home.tap_disconnect") : L("home.tap_connect"))
    }
}

private struct NodeCard: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        Button { model.tab = .nodes } label: {
            HStack(spacing: Space.l) {
                if let n = model.currentNode, let f = model.flag(n) {
                    Text(f).font(.title2)
                } else {
                    Image(systemName: "globe").font(.title3).foregroundStyle(Theme.text3)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(L("home.current_node")).font(.caption).foregroundStyle(Theme.text3)
                    Text(model.currentNode.map { NodeFlag.displayName($0.name) } ?? "—").font(.body.weight(.semibold)).foregroundStyle(Theme.text).lineLimit(1)
                }
                Spacer(minLength: Space.m)
                if let d = model.currentNode.flatMap({ model.delays[$0.name] }) {
                    Text(Fmt.delay(d)).font(.footnote.weight(.semibold).monospacedDigit()).foregroundStyle(Theme.delay(d))
                }
                Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).foregroundStyle(Theme.text3)
            }
            .padding(Space.xl).cardBackground()
        }
        .buttonStyle(.plain)
    }
}

private struct TrafficCard: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let t = model.traffic, on = model.connected
        Card(title: L("home.traffic"), icon: "waveform.path.ecg") {
            Text(L("home.traffic_range", AppModel.historySeconds / 60)).font(.caption).foregroundStyle(Theme.text3)
        } content: {
            HStack(spacing: Space.xl) {
                speed("arrow.down", Theme.accentText, L("home.down_speed"), on ? Fmt.speedParts(t.down) : ("—", ""))
                speed("arrow.up", Theme.amber, L("home.up_speed"), on ? Fmt.speedParts(t.up) : ("—", ""))
            }
            chart.frame(height: 110)
            Divider()
            HStack {
                total(L("home.down_total"), on ? Fmt.bytes(t.totalDown) : "—")
                Spacer()
                total(L("home.up_total"), on ? Fmt.bytes(t.totalUp) : "—")
                Spacer()
                total(L("home.active_conns"), on ? "\(t.activeConnections)" : "—")
            }
        }
    }

    private var chart: some View {
        let peak = max(16 * 1024, model.history.map { max($0.up, $0.down) }.max() ?? 0) * 1.15
        return Chart(model.history) { s in
            AreaMark(x: .value("t", s.id), y: .value("v", s.down), series: .value("k", "down"))
                .foregroundStyle(LinearGradient(colors: [Theme.accent.opacity(0.28), Theme.accent.opacity(0.02)], startPoint: .top, endPoint: .bottom))
            LineMark(x: .value("t", s.id), y: .value("v", s.down), series: .value("k", "down")).foregroundStyle(Theme.accent)
            LineMark(x: .value("t", s.id), y: .value("v", s.up), series: .value("k", "up")).foregroundStyle(Theme.amberFill)
        }
        .chartXScale(domain: model.history.first!.id ... model.history.last!.id)
        .chartYScale(domain: 0 ... peak)
        .chartXAxis(.hidden).chartYAxis(.hidden)
        .accessibilityHidden(true)
    }

    private func speed(_ icon: String, _ tint: Color, _ label: String, _ v: (String, String)) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Label(label, systemImage: icon).font(.caption).foregroundStyle(tint)
            HStack(alignment: .firstTextBaseline, spacing: Space.xs) {
                Text(v.0).font(.system(.title, design: .rounded).weight(.semibold).monospacedDigit()).foregroundStyle(Theme.text)
                Text(v.1).font(.caption).foregroundStyle(Theme.text2)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func total(_ label: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(label).font(.caption).foregroundStyle(Theme.text3)
            Text(value).font(.footnote.weight(.semibold).monospacedDigit()).foregroundStyle(Theme.text)
        }
    }
}

private struct SiteTestCard: View {
    @Environment(AppModel.self) private var model
    @State private var adding = false
    @State private var name = ""
    @State private var url = ""

    var body: some View {
        Card(title: L("home.site_test"), icon: "bolt") {
            Button { model.sites.forEach(model.testSite) } label: { Image(systemName: "arrow.clockwise") }.accessibilityLabel(L("home.site_test_all"))
            Button { name = ""; url = ""; adding = true } label: { Image(systemName: "plus") }.accessibilityLabel(L("home.site_add"))
                .padding(.leading, Space.m)
        } content: {
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Space.m), count: 3), spacing: Space.m) {
                ForEach(model.sites, id: \.self, content: tile)
            }
            Text(model.sites.isEmpty ? L("home.site_empty") : L("home.site_hint_direct")).font(.caption).foregroundStyle(Theme.text3)
        }
        .alert(L("home.site_add"), isPresented: $adding) {
            TextField("https://…", text: $url).keyboardType(.URL).textInputAutocapitalization(.never)
            TextField(L("home.site_name"), text: $name)
            Button(L("common.add")) { model.addSite(name: name, url: url) }
            Button(L("common.cancel"), role: .cancel) {}
        }
    }

    private func tile(_ s: TestSite) -> some View {
        Button { model.testSite(s) } label: {
            VStack(spacing: Space.s) {
                Group {
                    if let i = model.siteIcons[s.url] {
                        Image(uiImage: i).resizable().scaledToFit().padding(Space.xs).background(.white)
                    } else {
                        Text(s.name.prefix(1)).font(.headline).foregroundStyle(Theme.accentText).frame(maxWidth: .infinity, maxHeight: .infinity).background(Theme.accentSoft)
                    }
                }
                .frame(width: 34, height: 34).clipShape(RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
                Text(s.name).font(.caption.weight(.medium)).foregroundStyle(Theme.text).lineLimit(1)
                Group {
                    switch model.siteResults[s.url] {
                    case nil: Text(L("home.site_test_one")).foregroundStyle(Theme.accentText)
                    case .testing: ProgressView().controlSize(.mini)
                    case let .ok(ms): Text("\(ms) ms").foregroundStyle(Theme.delay(ms)).monospacedDigit()
                    case .failed: Text(L("home.site_failed")).foregroundStyle(Theme.red)
                    }
                }
                .font(.caption2.weight(.semibold)).frame(height: 14)
            }
            .frame(maxWidth: .infinity).padding(.vertical, Space.l)
            .background(Theme.inset.opacity(0.6), in: RoundedRectangle(cornerRadius: Radius.control + 2, style: .continuous))
        }
        .buttonStyle(.plain)
        .contextMenu { Button(L("common.delete"), systemImage: "trash", role: .destructive) { model.removeSite(s) } }
        .onAppear { model.loadIcon(s) }
    }
}

private struct IpCard: View {
    @Environment(AppModel.self) private var model
    @State private var reveal = false

    var body: some View {
        Card(title: L("home.ip_title"), icon: "mappin.and.ellipse") {
            if model.ipLoading { ProgressView().controlSize(.small) } else {
                Button { model.refreshIp() } label: { Image(systemName: "arrow.clockwise") }.accessibilityLabel(L("home.ip_refresh"))
            }
        } content: {
            if let ip = model.ip {
                HStack(spacing: Space.m) {
                    if let f = NodeFlag.flag(countryCode: ip.countryCode) { Text(f).font(.title3) }
                    Text(ip.country.isEmpty ? "—" : ip.country).font(.title3.weight(.semibold)).foregroundStyle(Theme.text)
                    Spacer()
                    Text(reveal ? ip.ip : "••••••••").font(.footnote.monospaced()).foregroundStyle(Theme.text2).lineLimit(1).textSelection(.enabled)
                    Button { reveal.toggle() } label: { Image(systemName: reveal ? "eye.slash" : "eye") }
                        .accessibilityLabel(reveal ? L("home.ip_hide") : L("home.ip_show"))
                }
                row(L("home.ip_isp"), ip.isp)
                row(L("home.ip_asn"), ip.asn)
                row(L("home.ip_location"), [ip.city, ip.region].filter { !$0.isEmpty }.joined(separator: ", "))
            } else {
                Text(model.ipError ?? L("home.ip_loading")).font(.footnote).foregroundStyle(model.ipError == nil ? Theme.text3 : Theme.red)
            }
        }
        .task { if model.ip == nil { model.refreshIp() } }
    }

    @ViewBuilder private func row(_ label: String, _ value: String) -> some View {
        if !value.isEmpty {
            LabeledContent(label) { Text(value).foregroundStyle(Theme.text) }.font(.footnote).foregroundStyle(Theme.text3)
        }
    }
}

private struct Welcome: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        VStack(spacing: Space.xxl) {
            VStack(spacing: Space.l) {
                Image(uiImage: UIImage(named: "logo.png") ?? UIImage()).resizable().scaledToFit().frame(width: 84, height: 84)
                Text(L("welcome.title")).font(.title2.bold()).foregroundStyle(Theme.text)
                Text(L("welcome.subtitle")).font(.subheadline).foregroundStyle(Theme.text2)
            }
            .multilineTextAlignment(.center).padding(.top, Space.xxl)
            AddSubscriptionForm()
            VStack(alignment: .leading, spacing: Space.xl) {
                point("lock", L("welcome.p1_title"), L("welcome.p1_detail"))
                point("checkmark.shield", L("welcome.p2_title"), L("welcome.p2_detail"))
                point("arrow.triangle.2.circlepath", L("welcome.p3_title"), L("welcome.p3_detail"))
            }
            .frame(maxWidth: .infinity, alignment: .leading).padding(Space.xl).cardBackground()
            VStack(spacing: Space.m) {
                Text(L("welcome.lan_hint")).font(.caption).foregroundStyle(Theme.text3).multilineTextAlignment(.center)
                Button(L("lan.section")) { model.tab = .settings }.font(.footnote.weight(.semibold))
            }
        }
    }

    private func point(_ icon: String, _ title: String, _ detail: String) -> some View {
        HStack(spacing: Space.l) {
            Image(systemName: icon).foregroundStyle(Theme.accentText).frame(width: 36, height: 36)
                .background(Theme.accentSoft, in: RoundedRectangle(cornerRadius: Radius.control, style: .continuous))
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.subheadline.weight(.semibold)).foregroundStyle(Theme.text)
                Text(detail).font(.footnote).foregroundStyle(Theme.text2)
            }
        }
    }
}
