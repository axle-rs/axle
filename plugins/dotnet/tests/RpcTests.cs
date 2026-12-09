using System.Text.Json.Nodes;

namespace Axle.Plugin.Dotnet.Tests;

[TestClass]
public sealed class RpcTests
{
    static bool Echo(string method, JsonNode? parameters, out JsonNode? result)
    {
        result = parameters?.DeepClone();
        return method switch
        {
            "echo" => true,
            "fail" => throw new PluginException("it broke"),
            _ => false,
        };
    }

    [TestMethod]
    public void AnswersEachRequestOnItsOwnLine()
    {
        var input = new StringReader(string.Join('\n',
            """{"jsonrpc":"2.0","id":1,"method":"echo","params":["é"]}""",
            "",
            """{"jsonrpc":"2.0","method":"echo"}""",
            """{"jsonrpc":"2.0","id":"two","method":"fail"}""",
            """{"jsonrpc":"2.0","id":3,"method":"dependencies"}""",
            """{"jsonrpc":"2.0","id":4,"method":["echo"]}""",
            "[1,2]",
            "not json",
            """{"jsonrpc":"2.0","method":"exit"}""",
            """{"jsonrpc":"2.0","id":5,"method":"echo"}"""));
        var output = new StringWriter();
        Rpc.Serve(input, output, Echo);
        CollectionAssert.AreEqual(
            new[]
            {
                """{"jsonrpc":"2.0","id":1,"result":["é"]}""",
                """{"jsonrpc":"2.0","id":"two","error":{"code":-32000,"message":"it broke"}}""",
                """{"jsonrpc":"2.0","id":3,"error":{"code":-32601,"message":"the plugin can't answer dependencies"}}""",
                """{"jsonrpc":"2.0","id":4,"error":{"code":-32601,"message":"the plugin can't answer that"}}""",
                """{"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"the message is not an object"}}""",
                """{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"the line is not JSON"}}""",
            },
            output.ToString().Split('\n', StringSplitOptions.RemoveEmptyEntries));
        Assert.DoesNotContain("\r", output.ToString());
    }
}
