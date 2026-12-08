import java.util.List;

class Main {
    boolean m(Object o, List<String> l) {
        return getClass() instanceof Class<? extends Main> && l instanceof java.util.ArrayList<String>;
    }
}
