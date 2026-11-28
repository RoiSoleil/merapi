import java.util.ArrayList;
import java.util.List;
import java.util.function.Function;

public class Main {
    interface Shape {
        double area();
    }

    static final class Square implements Shape {
        private final double side;

        Square(double side) {
            this.side = side;
        }

        public double area() {
            return side * side;
        }
    }

    public static void main(String[] args) {
        List<Shape> shapes = new ArrayList<>();
        shapes.add(new Square(2));
        shapes.add(() -> 1.5);
        Function<Shape, String> show = s -> String.valueOf(s.area());
        StringBuilder out = new StringBuilder();
        for (Shape s : shapes) {
            out.append(show.apply(s)).append(' ');
        }
        String text = "lines";
        switch (text) {
            case "lines":
                out.append("switch");
                break;
            default:
                out.append("other");
        }
        System.out.println(out);
    }
}
