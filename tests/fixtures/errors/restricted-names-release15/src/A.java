import java.util.List;
class record {}
interface sealed {}
class permits extends Exception {}
class yield {}
class A extends record implements sealed {
    List<record> l;
    sealed s;
    permits[] p;
    yield y;
    <T extends record> record m(record r, yield q) throws permits {
        record x = null;
        sealed[] z = null;
        Object o = (record) null;
        boolean b = o instanceof record;
        new record();
        List<? extends sealed> w = null;
        for (record e : new record[0]) {}
        return x;
    }
}
