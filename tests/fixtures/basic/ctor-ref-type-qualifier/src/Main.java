import java.net.MalformedURLException;
import java.net.URL;
import java.util.function.Function;
public class Main {
    interface Converter<T, E extends Throwable> {
        @SuppressWarnings("deprecation")
        Converter<URL, MalformedURLException> URL = URL::new;
        T apply(String s) throws E;
    }
    static Function<String, StringBuilder> StringBuilder = StringBuilder::new;
    public static void main(String[] args) throws Exception {
        System.out.println(Converter.URL.apply("http://example.com/x").getPath());
        System.out.println(StringBuilder.apply("sb").reverse());
        Function<String, java.lang.StringBuilder> f2 = java.lang.StringBuilder::new;
        System.out.println(f2.apply("ab").length());
    }
}
