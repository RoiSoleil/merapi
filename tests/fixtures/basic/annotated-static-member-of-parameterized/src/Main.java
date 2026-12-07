import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;
import java.util.Map;

public class Main {
    @Retention(RetentionPolicy.RUNTIME)
    @Target(ElementType.TYPE_USE)
    @interface B {}

    static String m(Map<String, String>.@B Entry<String, String> e) {
        return e.getKey() + "=" + e.getValue();
    }

    public static void main(String[] args) throws Exception {
        System.out.println(m(Map.entry("k", "v")));
        System.out.println(Main.class.getDeclaredMethod("m", Map.Entry.class).getGenericParameterTypes()[0]);
    }
}
