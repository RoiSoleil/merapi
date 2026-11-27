package modern;

import java.util.List;
import java.util.function.IntBinaryOperator;

sealed interface Expr permits Num, Add, Mul, Neg {}

record Num(int value) implements Expr {}

record Add(Expr left, Expr right) implements Expr {}

record Mul(Expr left, Expr right) implements Expr {
    Mul {
        if (left == null || right == null) {
            throw new IllegalArgumentException();
        }
    }
}

final class Neg implements Expr {
    final Expr inner;

    Neg(Expr inner) {
        this.inner = inner;
    }
}

record Pair<A, B>(@Deprecated A first, B second) {
    static <A> Pair<A, A> twin(A a) {
        return new Pair<>(a, a);
    }
}

public class Modern {
    private int secret = 5;

    class Peer {
        int peek() {
            return secret;
        }
    }

    static int eval(Expr e) {
        return switch (e) {
            case Num n -> n.value();
            case Add(Expr l, Expr r) -> eval(l) + eval(r);
            case Mul(Num(var a), Num(var b)) when a == 0 || b == 0 -> 0;
            case Mul m -> eval(m.left()) * eval(m.right());
            case Neg n -> -eval(n.inner);
        };
    }

    static String describe(Object o) {
        if (o instanceof String s && !s.isEmpty()) {
            return "string " + s.length();
        }
        return switch (o) {
            case null -> "null";
            case Integer i when i > 10 -> "big " + i;
            case Integer i -> "int " + i;
            case int[] arr -> "array " + arr.length;
            default -> "other";
        };
    }

    static int yields(String day) {
        return switch (day) {
            case "MON", "TUE" -> 1;
            case "SAT" -> {
                int x = day.length();
                yield x * 2;
            }
            default -> 0;
        };
    }

    static String text() {
        return """
            Hello,
              text "block" \
            end
            """;
    }

    public static void main(String[] args) {
        Expr e = new Add(new Num(2), new Mul(new Num(3), new Neg(new Num(4))));
        System.out.println(eval(e) + " " + eval(new Mul(new Num(0), new Num(9))));
        System.out.println(describe("abc") + "," + describe(42) + "," + describe(3) + "," + describe(new int[2]) + "," + describe(null) + "," + describe(1.0));
        System.out.println(yields("TUE") + yields("SAT") + yields("SUN"));
        System.out.print(text());
        System.out.println(Pair.twin("x") + " " + new Modern().new Peer().peek());
        var list = List.of(1, 2, 3);
        IntBinaryOperator op = Integer::sum;
        int total = 0;
        for (var v : list) {
            total = op.applyAsInt(total, v);
        }
        System.out.println(total + " " + new Num(7).equals(new Num(7)) + " " + new Num(7).hashCode());
    }
}
