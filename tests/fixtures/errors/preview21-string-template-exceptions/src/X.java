import java.io.IOException;

public class X {
    interface Thrower extends StringTemplate.Processor<String, IOException> {}
    static String m(Thrower t) {
        return t."w\{3}";
    }
    static String n(Thrower t) {
        try {
            return t."ok";
        } catch (IOException e) {
            return STR."failed \{e.getMessage()}";
        }
    }
}
