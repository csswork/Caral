using System.Text.Json.Serialization;

namespace Caral.Core;

/// <summary>
/// 逻辑层用到的 JSON 类型（编译时生成序列化代码）。Windows 界面以 Native AOT 发布，
/// 运行时没有反射式 JSON：不在这里登记的类型读写会失败。
/// </summary>
[JsonSourceGenerationOptions(WriteIndented = true, UseStringEnumConverter = true)]
[JsonSerializable(typeof(Prefs))]
[JsonSerializable(typeof(Dictionary<string, string>))]
internal sealed partial class CoreJson : JsonSerializerContext;
