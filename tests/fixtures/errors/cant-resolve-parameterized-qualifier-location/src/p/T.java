package p;
public class T<Y> {
    public class In<W> {}
    T<String>.Gone a;
    T<Y>.Gone3 b;
    T<?>.Gone4 c;
    T<? extends Number>.In<Y>.Gone5 d;
}
