import java.lang.annotation.*;
@Retention(RetentionPolicy.CLASS) @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface DTA {}
class P {
    int test(java.util.List<String> xs) throws Exception {
        int n = 0;
        try (@DTA java.io.Reader r = new java.io.StringReader("")) { n = r.read(); }
        for (@DTA String s : xs) { n += s.length(); }
        return n;
    }
    int test2(String[][][] xss) {
        int n = 0;
        for (String s @DTA [] @DTA [] : xss) { n += s.hashCode(); }
        return n;
    }
}
