<template>
    <div class="header">
        <div class="left">
            <div class="nav">
                <span v-html="Left" class="button"></span>
                <span v-html="Right" class="button"></span>
                <span v-html="Refresh" class="button"></span>
            </div>
            <div class="search">
                <span v-html="Search"></span>
                <input type="text" v-model="searchText" placeholder="搜索" />
            </div>
        </div>
        <div class="right">
            <section v-if="$router"></section>
            <section v-else></section>
        </div>
    </div>
</template>

<script setup lang="ts">
import Left from '../assets/iconfont/left.svg?raw'
import Right from '../assets/iconfont/right.svg?raw'
import Search from '../assets/iconfont/search.svg?raw'
import Refresh from '../assets/iconfont/refresh.svg?raw'
import { ref } from 'vue'

const searchText = ref('')
</script>

<style scoped>
.header {
    width: 100%;
    height: 100%;
    padding-right: 120px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 16px;

    .left {
        display: flex;
        align-items: center;
        justify-content: flex-start;
        gap: 36px;

        .nav {
            display: flex;
            font-size: 20px;
        }

        .search {}
    }


    .button {
        cursor: pointer;
        padding: 10px;
        border-radius: var(--radius);

        &:hover {
            background-color: #ffffff1f;
        }
    }
}
</style>