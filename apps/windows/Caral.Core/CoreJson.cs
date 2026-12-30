using System.Text.Json.Serialization;

namespace Caral.Core;

/// <summary>
/// 逻辑层用到的 JSON 类型（编译时生成序列化代码，启动时不用反射）。新增要读写的类型时在这里登记。
/// </summary>
[JsonSourceGenerationOptions(WriteIndented = true, UseStringEnumConverter = true)]
[JsonSerializable(typeof(Prefs))]
[JsonSerializable(typeof(Dictionary<string, string>))]
internal sealed partial class CoreJson : JsonSerializerContext;
