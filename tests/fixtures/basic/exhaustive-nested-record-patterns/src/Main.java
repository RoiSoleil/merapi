public class Main {
    sealed interface Expr { }
    record Num(int v) implements Expr { }
    record Add(Expr l, Expr r) implements Expr { }
    record Mul(Expr l, Expr r) implements Expr { }

    static int eval(Expr e) {
        return switch (e) {
            case Num n -> n.v();
            case Add(var l, var r) -> eval(l) + eval(r);
            case Mul(Num(var a), Num(int b)) -> a * b;
            case Mul(Expr l, Expr r) -> eval(l) * eval(r);
        };
    }

    public static void main(String[] args) {
        System.out.println(eval(new Mul(new Add(new Num(1), new Num(2)), new Num(3))));
        System.out.println(eval(new Mul(new Num(4), new Num(5))));
    }
}
