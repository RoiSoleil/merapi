interface A {
}

interface G<T> {
}

class K {
}

class Bounds<T extends A & int[]> {
}

class Components<T, U extends A> {
    Object repeated = (A & A) null;
    Object arguments = (G<String> & G<Integer>) null;
    Object second = (A & K) null;
    Object array = (int[] & A) null;
    Object secondArray = (A & int[]) null;
    Object primitive = (int & A) null;
    Object variable = (T & A) null;
}
