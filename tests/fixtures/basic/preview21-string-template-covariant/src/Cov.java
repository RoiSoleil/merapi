public class Cov {
    static final class Up implements StringTemplate.Processor<String, RuntimeException> {
        public String process(StringTemplate st) { return st.interpolate().toUpperCase(); }
    }
    static abstract class Base implements StringTemplate.Processor<Integer, RuntimeException> {}
    static <P extends StringTemplate.Processor<String, RuntimeException>> String gen(P p, int x) { return p."g\{x}"; }
    public static void main(String[] args) {
        Up up = new Up();
        String s = up."hello \{args.length}";
        System.out.println(s);
        Base b = new Base() { public Integer process(StringTemplate st) { return st.fragments().size(); } };
        int n = b."a\{1}b\{2}c";
        System.out.println(n + gen(up, 3));
        StringTemplate.Processor<?, ?> w = up;
        try { Object o = w."w\{4}"; System.out.println(o); } catch (Throwable t) { }
    }
}
