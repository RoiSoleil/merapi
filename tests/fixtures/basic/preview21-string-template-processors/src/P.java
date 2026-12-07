import java.io.IOException;

public class P {
    interface Thrower extends StringTemplate.Processor<String, IOException> {}

    static final Thrower UPPER = st -> {
        if (st.values().contains("boom")) {
            throw new IOException("boom");
        }
        return st.interpolate().toUpperCase();
    };

    static String n(Thrower t, Object v) {
        try {
            return t."ok \{v} \{STR."in"}";
        } catch (IOException e) {
            return STR."""
                failed \{
                  e.getMessage()
                }!""";
        }
    }

    static <T extends CharSequence> String generic(T t, char c, double d) {
        return STR."\{t}:\{c}:\{d}:\{t.length() + 1}\{(String) null}";
    }

    public static void main(String[] args) {
        System.out.println(n(UPPER, "x"));
        System.out.println(n(UPPER, "boom"));
        System.out.println(generic(new StringBuilder("sb"), 'c', 1.5));
        StringTemplate.Processor<Integer, RuntimeException> len = st -> st.interpolate().length();
        int n = len."abc\{42}";
        System.out.println(n);
        System.out.println(java.util.FormatProcessor.FMT."%-4s\{"a"}|%x\{255}");
    }
}
