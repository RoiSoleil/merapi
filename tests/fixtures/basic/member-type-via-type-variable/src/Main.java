import java.util.Map;

public class Main {
    interface Message {
        interface Builder {
            String build();
        }

        Builder newBuilder();
    }

    interface Tagged {
        class Tag {
            static String name() {
                return "tag";
            }
        }
    }

    static class Text implements Message {
        public Builder newBuilder() {
            return () -> "text";
        }
    }

    static <M extends Message> String build(M m) {
        M.Builder b = m.newBuilder();
        Class<M.Builder> c = (Class<M.Builder>) (Class<?>) Message.Builder.class;
        return b.build() + " " + c.getSimpleName();
    }

    static <T extends Object & Tagged, E extends Map.Entry<String, String>> String tag(E e) {
        T.Tag t = new Tagged.Tag();
        Map.Entry<String, String> same = e;
        return T.Tag.name() + " " + (t != null) + " " + same.getKey();
    }

    public static void main(String[] args) {
        System.out.println(build(new Text()));
        System.out.println(Main.<Tagged, Map.Entry<String, String>>tag(Map.entry("k", "v")));
    }
}
