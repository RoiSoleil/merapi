import java.util.EnumMap;

public class Main {
    enum Color { RED, GREEN }

    static class Base {
        static final String NAME = "base";

        static String hello(String s) {
            return "hello " + s;
        }
    }

    static class Sub extends Base {
    }

    static <E extends Enum<E>> EnumMap<E, String> parse(Class<E> type, String key) {
        EnumMap<E, String> result = new EnumMap<>(type);
        result.put(E.valueOf(type, key), key.toLowerCase());
        return result;
    }

    static <T extends Base> String greet(T t) {
        return T.hello(T.NAME);
    }

    <S extends Sub> String inner() {
        return S.hello("inner");
    }

    public static void main(String[] args) {
        System.out.println(parse(Color.class, "GREEN"));
        System.out.println(greet(new Sub()));
        System.out.println(new Main().<Sub>inner());
    }
}
