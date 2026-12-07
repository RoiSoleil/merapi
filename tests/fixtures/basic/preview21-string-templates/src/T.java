import static java.lang.StringTemplate.RAW;
import static java.util.FormatProcessor.FMT;
import java.util.FormatProcessor;

public class T {
    static final String K = STR."abc";
    static <X> String gen(X x) { return STR."g\{x}"; }
    public static void main(String[] args) {
        int i = 3;
        long l = 4L;
        String s = "s";
        System.out.println(STR."a\{i}b\{l}c\{s}\{}d");
        System.out.println(STR."plain");
        System.out.println(StringTemplate.STR."q\{i}");
        StringTemplate t = RAW."r\{i}x\{s}";
        System.out.println(t.fragments() + " " + t.values());
        System.out.println(FMT."%05d\{i} %s\{s}");
        System.out.println(FormatProcessor.FMT."%d\{l}");
        StringTemplate.Processor<String, RuntimeException> p = st -> st.interpolate().toUpperCase();
        System.out.println(p."up\{s}");
        System.out.println(STR."""
            tb \{i}
              x\{s + "y"}
            end""");
        System.out.println(STR."n\{STR."in\{i}"}m");
        System.out.println(gen(5) + K);
    }
}
