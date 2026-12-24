import java.util.ArrayList;
import java.util.List;
import java.util.function.Supplier;

public class Main {
    static class Item {
        static class Part {
            public String toString() {
                return "part";
            }
        }

        public String toString() {
            return "item";
        }
    }

    int Item = 1;
    String java = "field";

    Supplier<Object> simple = Item::new;
    Supplier<Object> qualified = Main.Item::new;
    Supplier<Object> nested = Item.Part::new;
    Supplier<Object> full = java.lang.Object::new;

    static <T> T id(T t) {
        return t;
    }

    void run(int Item) {
        String ArrayList = "";
        Supplier<List<String>> list = ArrayList::new;
        Supplier<Object> part = id(Main.Item.Part::new);
        System.out.println(simple.get() + " " + qualified.get() + " " + nested.get());
        System.out.println(list.get() + " " + part.get() + " " + (full.get() != null) + Item);
    }

    public static void main(String[] args) {
        new Main().run(2);
    }
}
