String greeting = "Hello";

record Point(int x, int y) {}

int twice(int v) {
    return v * 2;
}

static String shout(String s) {
    return s.toUpperCase();
}

void main() {
    List<Point> points = new ArrayList<>();
    points.add(new Point(1, twice(2)));
    IO.println(greeting + " " + points);
    IO.println(shout("implicit"));
}
