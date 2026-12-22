import SwiftUI

@main
struct CaralApp: App {
    @State private var state = Result { try AppModel() }

    var body: some Scene {
        WindowGroup {
            switch state {
            case let .success(model):
                RootView().environment(model).tint(Theme.primary).preferredColorScheme(model.appearance.scheme)
            case let .failure(error):
                ContentUnavailableView(L("ios.start_failed"), systemImage: "exclamationmark.triangle", description: Text(error.localizedDescription))
            }
        }
    }
}

private struct RootView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        @Bindable var model = model
        TabView(selection: $model.tab) {
            Group {
                HomeView().tabItem { Label(L("nav.home"), systemImage: "power") }.tag(AppTab.home)
                NodesView().tabItem { Label(L("nav.nodes"), systemImage: "globe") }.tag(AppTab.nodes)
                RoutingView().tabItem { Label(L("nav.rules"), systemImage: "arrow.triangle.branch") }.tag(AppTab.routing)
                SubscriptionsView().tabItem { Label(L("nav.subscriptions"), systemImage: "square.stack.3d.up") }.tag(AppTab.subscriptions)
                SettingsView().tabItem { Label(L("nav.settings"), systemImage: "slider.horizontal.3") }.tag(AppTab.settings)
            }
        }
        .task { await model.run() }
        .alert(model.message ?? "", isPresented: Binding(get: { model.message != nil }, set: { if !$0 { model.message = nil } })) {
            Button(L("common.close"), role: .cancel) {}
        }
    }
}
