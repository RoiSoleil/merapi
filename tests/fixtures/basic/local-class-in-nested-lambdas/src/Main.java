import java.util.function.Function;
import java.util.function.IntFunction;
import java.util.function.Supplier;

public class Main {
    int field = 4;

    static int twoLevels(int before) {
        IntFunction<Supplier<Integer>> f = v -> () -> {
            class L {
                int g() { return v + before; }
            }
            return new L().g();
        };
        return f.apply(5).get();
    }

    static int unused(int before) {
        IntFunction<Supplier<Integer>> f = v -> () -> {
            class L {
                int g() { return v; }
            }
            return before;
        };
        return f.apply(5).get();
    }

    int threeLevels(String text) {
        int length = text.length();
        Function<Integer, Function<Integer, Supplier<Integer>>> f = a -> b -> () -> {
            int c = a + b;
            class L {
                int g() { return a * b + c + length + field; }
            }
            class M extends L {
                int g() { return super.g() + b; }
            }
            return new M().g();
        };
        return f.apply(2).apply(3).get();
    }

    static int loop() {
        int total = 0;
        for (int i = 0; i < 3; i++) {
            int n = i;
            IntFunction<Supplier<Integer>> f = v -> () -> {
                enum E {
                    X, Y;
                    int g() { return ordinal() + 1; }
                }
                class L {
                    int g() { return n + v + E.Y.g(); }
                }
                return new L().g();
            };
            total += f.apply(10).get();
        }
        return total;
    }

    public static void main(String[] args) {
        System.out.println(twoLevels(1) + " " + unused(2) + " " + new Main().threeLevels("abc") + " " + loop());
    }
}
