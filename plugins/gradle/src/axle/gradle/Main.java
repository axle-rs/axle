package axle.gradle;

import axle.plugin.Rpc;
import java.io.IOException;

public final class Main {

    private Main() {}

    public static void main(String[] arguments) throws IOException {
        Rpc.run(new Gradle());
    }
}
