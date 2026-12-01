package q;

import java.lang.reflect.Modifier;

import p.Point;

public class Main {
    @SuppressWarnings("deprecation")
    public static void main(String[] args) {
        Point p = new Point(3);
        System.out.println(Point.EDITED + " " + p.getX());
        System.out.println(Modifier.toString(Point.class.getModifiers()));
    }
}
