import java.io.IOException;

public class E {
    interface Thrower extends StringTemplate.Processor<String, IOException> {}
    static void v() {}
    @SuppressWarnings("rawtypes")
    static void m(StringTemplate.Processor raw, Thrower t, String s) {
        String a = s."x\{1}";
        Object b = raw."y\{2}";
        String c = STR."z\{v()}";
        String d = t."w\{3}";

        String f = STR."lambda \{() -> 1}";
    }
}
