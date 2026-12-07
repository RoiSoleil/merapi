import java.util.List;

public class H {
    record Pt(int x, int y) {}
    public static void main(String[] args) {
        Object o = new Pt(1, 2);
        if (o instanceof Pt(var x, var y)) System.out.println(x + y + " " + List.of(1).getFirst());
    }
}
