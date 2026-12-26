sealed interface S permits S0, L {
}

record L() implements S {
}

sealed interface S0 extends S permits S1, L0 {
}

record L0() implements S0 {
}

sealed interface S1 extends S0 permits S2, L1 {
}

record L1() implements S1 {
}

sealed interface S2 extends S1 permits S3, L2 {
}

record L2() implements S2 {
}

sealed interface S3 extends S2 permits S4, L3 {
}

record L3() implements S3 {
}

sealed interface S4 extends S3 permits S5, L4 {
}

record L4() implements S4 {
}

sealed interface S5 extends S4 permits S6, L5 {
}

record L5() implements S5 {
}

sealed interface S6 extends S5 permits S7, L6 {
}

record L6() implements S6 {
}

sealed interface S7 extends S6 permits S8, L7 {
}

record L7() implements S7 {
}

sealed interface S8 extends S7 permits S9, L8 {
}

record L8() implements S8 {
}

sealed interface S9 extends S8 permits S10, L9 {
}

record L9() implements S9 {
}

sealed interface S10 extends S9 permits S11, L10 {
}

record L10() implements S10 {
}

sealed interface S11 extends S10 permits S12, L11 {
}

record L11() implements S11 {
}

sealed interface S12 extends S11 permits S13, L12 {
}

record L12() implements S12 {
}

sealed interface S13 extends S12 permits S14, L13 {
}

record L13() implements S13 {
}

sealed interface S14 extends S13 permits S15, L14 {
}

record L14() implements S14 {
}

sealed interface S15 extends S14 permits S16, L15 {
}

record L15() implements S15 {
}

sealed interface S16 extends S15 permits S17, L16 {
}

record L16() implements S16 {
}

sealed interface S17 extends S16 permits S18, L17 {
}

record L17() implements S17 {
}

sealed interface S18 extends S17 permits S19, L18 {
}

record L18() implements S18 {
}

sealed interface S19 extends S18 permits S20, L19 {
}

record L19() implements S19 {
}

sealed interface S20 extends S19 permits S21, L20 {
}

record L20() implements S20 {
}

sealed interface S21 extends S20 permits S22, L21 {
}

record L21() implements S21 {
}

sealed interface S22 extends S21 permits S23, L22 {
}

record L22() implements S22 {
}

sealed interface S23 extends S22 permits S24, L23 {
}

record L23() implements S23 {
}

sealed interface S24 extends S23 permits S25, L24 {
}

record L24() implements S24 {
}

sealed interface S25 extends S24 permits S26, L25 {
}

record L25() implements S25 {
}

sealed interface S26 extends S25 permits S27, L26 {
}

record L26() implements S26 {
}

sealed interface S27 extends S26 permits S28, L27 {
}

record L27() implements S27 {
}

sealed interface S28 extends S27 permits S29, L28 {
}

record L28() implements S28 {
}

sealed interface S29 extends S28 permits S30, L29 {
}

record L29() implements S29 {
}

sealed interface S30 extends S29 permits S31, L30 {
}

record L30() implements S30 {
}

sealed interface S31 extends S30 permits S32, L31 {
}

record L31() implements S31 {
}

sealed interface S32 extends S31 permits S33, L32 {
}

record L32() implements S32 {
}

sealed interface S33 extends S32 permits S34, L33 {
}

record L33() implements S33 {
}

sealed interface S34 extends S33 permits S35, L34 {
}

record L34() implements S34 {
}

sealed interface S35 extends S34 permits S36, L35 {
}

record L35() implements S35 {
}

sealed interface S36 extends S35 permits S37, L36 {
}

record L36() implements S36 {
}

sealed interface S37 extends S36 permits S38, L37 {
}

record L37() implements S37 {
}

sealed interface S38 extends S37 permits S39, L38 {
}

record L38() implements S38 {
}

sealed interface S39 extends S38 permits L39 {
}

record L39() implements S39 {
}

public class Main {
    static int depth(S s) {
        return switch (s) {
            case L l -> 0;
            case L0 l -> 1;
            case L1 l -> 2;
            case L2 l -> 3;
            case L3 l -> 4;
            case L4 l -> 5;
            case L5 l -> 6;
            case L6 l -> 7;
            case L7 l -> 8;
            case L8 l -> 9;
            case L9 l -> 10;
            case L10 l -> 11;
            case L11 l -> 12;
            case L12 l -> 13;
            case L13 l -> 14;
            case L14 l -> 15;
            case L15 l -> 16;
            case L16 l -> 17;
            case L17 l -> 18;
            case L18 l -> 19;
            case L19 l -> 20;
            case L20 l -> 21;
            case L21 l -> 22;
            case L22 l -> 23;
            case L23 l -> 24;
            case L24 l -> 25;
            case L25 l -> 26;
            case L26 l -> 27;
            case L27 l -> 28;
            case L28 l -> 29;
            case L29 l -> 30;
            case L30 l -> 31;
            case L31 l -> 32;
            case L32 l -> 33;
            case L33 l -> 34;
            case L34 l -> 35;
            case L35 l -> 36;
            case L36 l -> 37;
            case L37 l -> 38;
            case L38 l -> 39;
            case L39 l -> 40;
        };
    }

    public static void main(String[] args) {
        System.out.println(depth(new L()) + " " + depth(new L39()));
    }
}
