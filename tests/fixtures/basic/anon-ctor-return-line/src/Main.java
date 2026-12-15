import java.util.ArrayList;
import java.util.List;
import java.util.function.Supplier;

public class Main {
    List<String> plain() {
        return new ArrayList<String>() {{
            add("a");
            add("b");
        }};
    }

    List<Supplier<Integer>> bound(String s) {
        return new ArrayList<Supplier<Integer>>() {{
            add(s::length);
        }};
    }

    List<Supplier<Integer>> fieldThenBlock(String s) {
        return new ArrayList<Supplier<Integer>>() {
            int x = 1;
            {
                add(s::length);
            }
        };
    }

    List<String> fieldOnly() {
        return new ArrayList<String>() {
            int x = 1;
        };
    }

    List<String> blockThenField() {
        return new ArrayList<String>() {
            {
                add("q");
            }
            int y =
                2;
        };
    }

    List<String> emptyBlock() {
        return new ArrayList<String>() {
            {
            }
        };
    }

    List<String> twoBlocks() {
        return new ArrayList<String>() {
            {
                add("x");
            }
            {
                add("y"); }
        };
    }

    public static void main(String[] args) {
        Main m = new Main();
        System.out.println(m.plain() + " " + m.bound("abc").get(0).get() + " "
            + m.fieldThenBlock("ab").get(0).get() + " " + m.fieldOnly() + " " + m.blockThenField() + " "
            + m.emptyBlock() + " " + m.twoBlocks());
    }
}
