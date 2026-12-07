public class Wild {
    static void m(StringTemplate.Processor<?, ?> w) {
        Object o = w."w\{4}";
        String s = w."s";
    }
}
