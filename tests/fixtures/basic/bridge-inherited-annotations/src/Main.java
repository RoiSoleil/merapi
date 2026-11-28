import java.lang.reflect.Method;
import java.util.Arrays;
import java.util.Comparator;

public class Main extends Base<String> {
    @Override
    public String get(String t) {
        return "sub " + t;
    }

    public static void main(String[] args) throws Exception {
        Method[] methods = Main.class.getDeclaredMethods();
        Arrays.sort(methods, Comparator.comparing(Method::toGenericString));
        for (Method m : methods) {
            System.out.println(m.toGenericString() + " bridge=" + m.isBridge()
                    + " " + Arrays.toString(m.getDeclaredAnnotations())
                    + " " + Arrays.deepToString(m.getParameterAnnotations()));
        }
        Main main = new Main();
        main.plain();
        System.out.println(main.withArg("x", 1) + " " + main.get("y"));
    }
}
