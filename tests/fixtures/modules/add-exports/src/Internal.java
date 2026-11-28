import jdk.internal.misc.VM;

public class Internal {
    boolean booted() {
        return VM.isBooted();
    }

    Class<?> net() {
        return sun.nio.ch.Net.class;
    }

    Class<?> reflect() {
        return jdk.internal.reflect.Reflection.class;
    }
}
